//! Line-preserving detection of writes to replicated fields.
//!
//! Round 2 reuses the `reactive` instrumentation for the forms both share
//! (plain and compound assignment, named brackets). What `reactive` does not
//! collect is the set the plan needs for replication (3.2.4): in-place member
//! and index writes (`self.loot[i] = v`, `self.pos.x = v`) and the mutating
//! `table.*` calls, which contain no assignment at all.
//!
//! This module finds those writes and reports the forms it cannot support, so
//! the caller can emit MINT1207 at the right line. It never rewrites text: the
//! caller inserts at byte offsets, which is what keeps line numbers intact.

use crate::invariant::Invariant;
use full_moon::{
    ast::{Expression, FunctionArgs, FunctionCall, Index, Prefix, Suffix, Var},
    node::Node,
    visitors::Visitor,
};

#[derive(Debug, PartialEq, Eq)]
pub enum WriteForm {
    /// `self.f = e`, `self.f += e`, `self["f"] = e`.
    Direct,
    /// `self.f.k = e`, `self.f[i] = e`: the field holds a table or a value with
    /// members, and the field's identity does not change, so replication only
    /// needs a dirty bit.
    InPlace,
    /// `table.insert(self.f, ...)` and friends: the mutation lives inside the
    /// call, so no assignment is present to instrument.
    MutatingCall,
}

#[derive(Debug)]
pub struct Write {
    /// Byte range of the whole statement or call.
    pub start: usize,
    pub end: usize,
    pub field: String,
    pub form: WriteForm,
    /// More than one target or value: `reactive` rejects this and so must
    /// replication (MINT1207), because the inserted mark would be ambiguous.
    pub multiple: bool,
    /// A computed index whose value is not a literal string.
    #[allow(dead_code, reason = "set by the P1 rule check, read by MINT1207")]
    pub dynamic: bool,
}

/// `table.*` calls that mutate their first argument.
const MUTATORS: [&str; 5] = [
    "table.insert",
    "table.remove",
    "table.clear",
    "table.sort",
    "table.move",
];

/// True when `expr` is the plain name `self`.
fn is_self(prefix: &Prefix) -> bool {
    matches!(prefix, Prefix::Name(name) if name.token().to_string() == "self")
}

fn literal_index_name(index: &Index) -> Option<String> {
    match index {
        Index::Dot { name, .. } => Some(name.token().to_string()),
        Index::Brackets { expression, .. } => match expression.as_ref() {
            Expression::String(token) => match token.token().token_type() {
                full_moon::tokenizer::TokenType::StringLiteral { literal, .. }
                    if !literal.contains('\\') =>
                {
                    Some(literal.to_string())
                }
                _ => None,
            },
            _ => None,
        },
        _ => None,
    }
}

/// The replicated field named by `self.<field>`, if the expression is exactly
/// that (one suffix, a dot, and the field is in `fields`).
fn direct_field(var: &Var, fields: &[String]) -> Option<String> {
    let Var::Expression(expr) = var else {
        return None;
    };
    if !is_self(expr.prefix()) {
        return None;
    }
    let suffixes = expr.suffixes().collect::<Vec<_>>();
    let [Suffix::Index(index)] = suffixes.as_slice() else {
        return None;
    };
    let field = literal_index_name(index)?;
    fields.iter().find(|f| **f == field).cloned()
}

/// The replicated field whose members `expr` mutates, when `expr` starts with
/// `self.<field>` and has at least one more suffix.
fn in_place_field(expr: &Var, fields: &[String]) -> Option<String> {
    let Var::Expression(value) = expr else {
        return None;
    };
    if !is_self(value.prefix()) {
        return None;
    }
    let suffixes = value.suffixes().collect::<Vec<_>>();
    let [Suffix::Index(index), ..] = suffixes.as_slice() else {
        return None;
    };
    if suffixes.len() < 2 {
        return None;
    }
    let field = literal_index_name(index)?;
    fields.iter().find(|f| **f == field).cloned()
}

/// The first argument of `f(...)` when it is a plain variable.
fn first_argument(args: &FunctionArgs) -> Option<&Var> {
    let FunctionArgs::Parentheses { arguments, .. } = args else {
        return None;
    };
    match arguments.iter().next() {
        Some(Expression::Var(var)) => Some(var),
        _ => None,
    }
}

/// `table.<mutator>(self.<field>, ...)`, which mutates the field with no
/// assignment for the reactive collector to see.
///
/// A statement call is parsed as a [`VarExpression`], not a [`FunctionCall`], so
/// the scan lives here rather than on `visit_function_call`.
fn mutating_call(prefix: &Prefix, suffixes: &[&Suffix], fields: &[String]) -> Option<String> {
    let Prefix::Name(root) = prefix else {
        return None;
    };
    if root.token().to_string() != "table" {
        return None;
    }
    let [
        Suffix::Index(Index::Dot { name, .. }),
        Suffix::Call(full_moon::ast::Call::AnonymousCall(args)),
        ..,
    ] = suffixes
    else {
        return None;
    };
    let mut text = String::from("table.");
    text.push_str(&name.token().to_string());
    if !MUTATORS.contains(&text.as_str()) {
        return None;
    }
    direct_field(first_argument(args)?, fields)
}

struct Collector<'a> {
    fields: &'a [String],
    writes: Vec<Write>,
}

impl Collector<'_> {
    fn push(
        &mut self,
        start: full_moon::tokenizer::Position,
        end: full_moon::tokenizer::Position,
        field: &str,
        form: WriteForm,
        multiple: bool,
    ) {
        self.writes.push(Write {
            start: start.bytes(),
            end: end.bytes(),
            field: field.to_owned(),
            form,
            multiple,
            dynamic: false,
        });
    }
}

impl Visitor for Collector<'_> {
    fn visit_assignment(&mut self, assignment: &full_moon::ast::Assignment) {
        let multiple = assignment.variables().len() != 1 || assignment.expressions().len() != 1;
        let Some((start, end)) = assignment.range() else {
            return;
        };
        for var in assignment.variables() {
            // A direct field write is the simple case; only fall through to the
            // in-place form when the suffix list is longer than the field.
            if let Some(field) = direct_field(var, self.fields) {
                self.push(start, end, &field, WriteForm::Direct, multiple);
            } else if let Some(field) = in_place_field(var, self.fields) {
                self.push(start, end, &field, WriteForm::InPlace, multiple);
            }
        }
    }

    fn visit_compound_assignment(&mut self, assignment: &full_moon::ast::CompoundAssignment) {
        let Some((start, end)) = assignment.range() else {
            return;
        };
        if let Some(field) = direct_field(assignment.lhs(), self.fields) {
            self.push(start, end, &field, WriteForm::Direct, false);
        } else if let Some(field) = in_place_field(assignment.lhs(), self.fields) {
            self.push(start, end, &field, WriteForm::InPlace, false);
        }
    }

    /// Catches `table.insert(self.loot, x)` written as a statement, which the
    /// parser represents as a variable expression rather than a call node.
    fn visit_var_expression(&mut self, expr: &full_moon::ast::VarExpression) {
        let suffixes = expr.suffixes().collect::<Vec<_>>();
        let Some(field) = mutating_call(expr.prefix(), &suffixes, self.fields) else {
            return;
        };
        let Some((start, end)) = expr.range() else {
            return;
        };
        self.push(start, end, &field, WriteForm::MutatingCall, false);
    }

    /// The same call nested inside an expression, e.g. `x = table.insert(...)`.
    fn visit_function_call(&mut self, call: &FunctionCall) {
        let suffixes = call.suffixes().collect::<Vec<_>>();
        let Some(field) = mutating_call(call.prefix(), &suffixes, self.fields) else {
            return;
        };
        let Some((start, end)) = call.range() else {
            return;
        };
        self.push(start, end, &field, WriteForm::MutatingCall, false);
    }
}

/// `replicate(<field>)` written as a statement, which the parser represents as a
/// variable expression rather than a call node (the same reason the `table.*`
/// scan lives on `visit_var_expression`).
///
/// Returns the field name and the byte range of the whole statement, or an
/// error position when the form is malformed and the caller must report
/// MINT1208.
pub fn explicit_marks(
    body: &str,
    fields: &[String],
) -> (Vec<(String, usize, usize)>, Option<usize>) {
    explicit_marks_for_roots(body, fields, &[])
}

pub fn explicit_marks_for_roots(
    body: &str,
    fields: &[String],
    roots: &[&str],
) -> (Vec<(String, usize, usize)>, Option<usize>) {
    let ast = full_moon::parse(body).invariant("resolved body already parsed");
    // The results live on `Scan`, which is what walks the AST; declaring them
    // here as well was dead weight that read like the scan was unwired.
    struct Scan<'a> {
        fields: &'a [String],
        roots: &'a [&'a str],
        found: Vec<(String, usize, usize)>,
        misuse: Option<usize>,
    }
    impl Scan<'_> {
        /// Classify one `replicate(...)` occurrence. `args` is None when the
        /// call shape itself is wrong (no parentheses, not a call at all).
        fn record(
            &mut self,
            prefix: &Prefix,
            args: Option<&FunctionArgs>,
            start: usize,
            end: usize,
        ) {
            let Prefix::Name(root) = prefix else { return };
            if root.token().to_string() != "replicate" {
                return;
            }
            let Some(args) = args else {
                self.misuse = self.misuse.or(Some(start));
                return;
            };
            let FunctionArgs::Parentheses { arguments, .. } = args else {
                self.misuse = self.misuse.or(Some(start));
                return;
            };
            // Exactly one argument, and it must be a replicated field of this
            // class. Anything else is a diagnostic rather than a silent no-op.
            let names = arguments.iter().collect::<Vec<_>>();
            let [Expression::Var(var)] = names.as_slice() else {
                self.misuse = self.misuse.or(Some(start));
                return;
            };
            let field = match var {
                Var::Name(name) => {
                    let bare = name.token().to_string();
                    self.fields.iter().find(|f| **f == bare).cloned()
                }
                // `self.loot` or a System receiver with exactly one suffix.
                Var::Expression(expr) => {
                    let is_system = matches!(expr.prefix(), Prefix::Name(name) if self.roots.contains(&name.token().to_string().as_str()));
                    if is_system {
                        let suffixes = expr.suffixes().collect::<Vec<_>>();
                        match suffixes.as_slice() {
                            [Suffix::Index(Index::Dot { name, .. })] => self
                                .fields
                                .iter()
                                .find(|f| **f == name.token().to_string())
                                .cloned(),
                            _ => None,
                        }
                    } else {
                        direct_field(var, self.fields)
                    }
                }
                _ => None,
            };
            match field {
                Some(field) => self.found.push((field, start, end)),
                None => self.misuse = self.misuse.or(Some(start)),
            }
        }
    }
    impl Visitor for Scan<'_> {
        /// `replicate(...)` in expression position, and as a bare statement,
        /// which full_moon represents as a function call.
        fn visit_function_call(&mut self, call: &FunctionCall) {
            let Some((start, end)) = call.range() else {
                return;
            };
            let suffixes = call.suffixes().collect::<Vec<_>>();
            let args = match suffixes.first() {
                Some(Suffix::Call(full_moon::ast::Call::AnonymousCall(args))) => {
                    Some(args.as_ref())
                }
                _ => None,
            };
            // A method-style `replicate:x()` is not the intrinsic.
            if matches!(
                suffixes.first(),
                Some(Suffix::Call(full_moon::ast::Call::MethodCall(_)))
            ) {
                return;
            }
            self.record(call.prefix(), args, start.bytes(), end.bytes());
        }
    }
    let mut scan = Scan {
        fields,
        roots,
        found: Vec::new(),
        misuse: None,
    };
    scan.visit_ast(&ast);
    (scan.found, scan.misuse)
}

/// Every write to `fields` in `body`, in source order.
pub fn collect(body: &str, fields: &[String]) -> Vec<Write> {
    if fields.is_empty() {
        return Vec::new();
    }
    let ast = full_moon::parse(body).invariant("resolved body already parsed");
    let mut collector = Collector {
        fields,
        writes: Vec::new(),
    };
    collector.visit_ast(&ast);
    let mut writes = collector.writes;
    writes.sort_by_key(|write| write.start);
    writes
}

/// Writes through a statically resolved System receiver, excluding lexical
/// shadows. Positions refer to the unwrapped input, as with reactive inserts.
pub fn collect_for_root(body: &str, fields: &[String], root: &str) -> Vec<Write> {
    try_collect_for_root(body, fields, root).invariant("resolved body already parsed")
}

/// As `collect_for_root`, for a body that has not been checked yet: `None`
/// when the body is not Luau. The project loader looks for replica writes
/// before the bodies are parsed for their own errors, so a body with a syntax
/// error reaches it; that error is reported by the pass that owns it.
pub fn try_collect_for_root(body: &str, fields: &[String], root: &str) -> Option<Vec<Write>> {
    use crate::{body::free_references, diagnostics::Span};
    use std::collections::BTreeSet;
    if fields.is_empty() {
        return Some(vec![]);
    }
    let free: BTreeSet<usize> = free_references(&format!("\n{body}"), &[], 1)
        .unwrap_or_default()
        .into_iter()
        .filter(|r| r.name == root && r.location.line > 1)
        .map(|r| Span::at_line_column(body, r.location.line - 1, r.location.column).start)
        .collect();
    const PREFIX: &str = "local function __mint_replication()\n";
    let ast = full_moon::parse(&format!("{PREFIX}{body}\nend")).ok()?;
    struct Scan<'a> {
        root: &'a str,
        fields: &'a [String],
        free: BTreeSet<usize>,
        writes: Vec<Write>,
    }
    impl Scan<'_> {
        fn field(&self, var: &Var) -> Option<(String, bool)> {
            let Var::Expression(expr) = var else {
                return None;
            };
            let Prefix::Name(root) = expr.prefix() else {
                return None;
            };
            if root.token().to_string() != self.root
                || !self.free.contains(
                    &root
                        .token()
                        .start_position()
                        .bytes()
                        .checked_sub(PREFIX.len())?,
                )
            {
                return None;
            }
            let suffixes = expr.suffixes().collect::<Vec<_>>();
            let first = suffixes.first()?;
            let field = match first {
                Suffix::Index(Index::Dot { name, .. }) => name.token().to_string(),
                Suffix::Index(Index::Brackets { expression, .. }) => match expression.as_ref() {
                    Expression::String(token) => match token.token().token_type() {
                        full_moon::tokenizer::TokenType::StringLiteral { literal, .. }
                            if !literal.contains('\\') =>
                        {
                            literal.to_string()
                        }
                        _ => return None,
                    },
                    _ => return None,
                },
                _ => return None,
            };
            self.fields
                .contains(&field)
                .then_some((field, suffixes.len() > 1))
        }
        fn push(&mut self, node: &impl Node, field: String, form: WriteForm, multiple: bool) {
            if let Some((start, end)) = node.range() {
                self.writes.push(Write {
                    start: start.bytes() - PREFIX.len(),
                    end: end.bytes() - PREFIX.len(),
                    field,
                    form,
                    multiple,
                    dynamic: false,
                });
            }
        }
        fn call(&mut self, prefix: &Prefix, suffixes: &[&Suffix], node: &impl Node) {
            let Prefix::Name(root) = prefix else { return };
            if root.token().to_string() != "table" {
                return;
            }
            let [
                Suffix::Index(Index::Dot { name, .. }),
                Suffix::Call(full_moon::ast::Call::AnonymousCall(args)),
                ..,
            ] = suffixes
            else {
                return;
            };
            if !MUTATORS.contains(&format!("table.{}", name.token()).as_str()) {
                return;
            }
            let Some(arg) = first_argument(args) else {
                return;
            };
            if let Some((field, _)) = self.field(arg) {
                self.push(node, field, WriteForm::MutatingCall, false);
            }
        }
    }
    impl Visitor for Scan<'_> {
        fn visit_assignment(&mut self, node: &full_moon::ast::Assignment) {
            for var in node.variables() {
                if let Some((field, nested)) = self.field(var) {
                    self.push(
                        node,
                        field,
                        if nested {
                            WriteForm::InPlace
                        } else {
                            WriteForm::Direct
                        },
                        node.variables().len() != 1 || node.expressions().len() != 1,
                    );
                }
            }
        }
        fn visit_compound_assignment(&mut self, node: &full_moon::ast::CompoundAssignment) {
            if let Some((field, nested)) = self.field(node.lhs()) {
                self.push(
                    node,
                    field,
                    if nested {
                        WriteForm::InPlace
                    } else {
                        WriteForm::Direct
                    },
                    false,
                );
            }
        }
        fn visit_var_expression(&mut self, node: &full_moon::ast::VarExpression) {
            self.call(node.prefix(), &node.suffixes().collect::<Vec<_>>(), node);
        }
        fn visit_function_call(&mut self, node: &FunctionCall) {
            self.call(node.prefix(), &node.suffixes().collect::<Vec<_>>(), node);
        }
    }
    let mut scan = Scan {
        root,
        fields,
        free,
        writes: vec![],
    };
    scan.visit_ast(&ast);
    scan.writes.sort_by_key(|write| write.start);
    Some(scan.writes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(writes: &[Write]) -> Vec<(&str, &WriteForm)> {
        writes.iter().map(|w| (w.field.as_str(), &w.form)).collect()
    }

    #[test]
    fn a_body_that_is_not_luau_gives_no_answer_instead_of_a_panic() {
        // Found by the mutation test in Round 9 (a second `func Refresh()`
        // line inside a method of a class that reads a replicated System).
        let fields = vec!["score".to_owned()];
        assert!(
            try_collect_for_root("func Refresh()\nWorld.score = 1\n", &fields, "World").is_none()
        );
        // Negative controls: the same write in a body that parses, and no
        // fields to look for.
        let writes = try_collect_for_root("World.score = 1\n", &fields, "World");
        assert_eq!(writes.map(|writes| writes.len()), Some(1));
        assert_eq!(
            try_collect_for_root("func (", &[], "World").map(|writes| writes.len()),
            Some(0)
        );
    }

    #[test]
    fn system_writes_respect_lexical_shadowing_and_named_indices() {
        let fields = vec!["score".to_owned(), "items".to_owned()];
        let body = "World.score += 1\nWorld['score'] = 2\ndo local World = {} World.score = 3 end\nWorld.items[1] = 5\ntable.insert(World.items, 6)\n";
        let writes = collect_for_root(body, &fields, "World");
        assert_eq!(
            seen(&writes),
            vec![
                ("score", &WriteForm::Direct),
                ("score", &WriteForm::Direct),
                ("items", &WriteForm::InPlace),
                ("items", &WriteForm::MutatingCall)
            ]
        );
        for write in writes {
            assert!(body.is_char_boundary(write.start) && body.is_char_boundary(write.end));
        }
    }

    #[test]
    fn sees_every_supported_write_form() {
        let fields = vec!["hp".to_owned(), "loot".to_owned(), "pos".to_owned()];
        let body = concat!(
            "self.hp = 1\n",
            "self.hp += 2\n",
            "self.loot[#self.loot + 1] = 'gold'\n",
            "self.pos.x = 4\n",
            "table.insert(self.loot, 'gem')\n",
            "table.remove(self.loot, 1)\n",
        );
        assert_eq!(
            seen(&collect(body, &fields)),
            vec![
                ("hp", &WriteForm::Direct),
                ("hp", &WriteForm::Direct),
                ("loot", &WriteForm::InPlace),
                ("pos", &WriteForm::InPlace),
                ("loot", &WriteForm::MutatingCall),
                ("loot", &WriteForm::MutatingCall),
            ]
        );
    }

    #[test]
    fn ignores_other_fields_and_other_receivers() {
        let fields = vec!["hp".to_owned()];
        let writes = collect("self.mana = 1\nother.hp = 2\nself.hp = 3", &fields);
        assert_eq!(seen(&writes), vec![("hp", &WriteForm::Direct)]);
    }

    #[test]
    fn sees_writes_inside_nested_functions_callbacks_and_loops() {
        let fields = vec!["hp".to_owned()];
        let body = concat!(
            "local function inner() self.hp = 1 end\n",
            "task.spawn(function() self.hp += 1 end)\n",
            "for i = 1, 3 do self.hp = i end\n",
            "task.delay(1, function() self.hp = 9 end)\n",
        );
        let writes = collect(body, &fields);
        assert_eq!(
            writes.len(),
            4,
            "nested, callback and loop writes are found"
        );
        assert!(writes.iter().all(|w| w.form == WriteForm::Direct));
    }

    #[test]
    fn reports_multi_assignment_as_unsupported() {
        let fields = vec!["hp".to_owned()];
        let writes = collect("self.hp, x = 1, 2", &fields);
        assert!(writes.iter().any(|w| w.multiple));
    }

    #[test]
    fn finds_replicate_on_a_field_and_rejects_misuse() {
        let fields = vec!["loot".to_owned()];
        let (marks, misuse) = explicit_marks("replicate(self.loot)", &fields);
        assert_eq!(marks.len(), 1, "self form is found");
        assert_eq!(marks[0].0, "loot");
        assert!(misuse.is_none());

        let (marks, misuse) = explicit_marks("replicate(loot)", &fields);
        assert_eq!(marks.len(), 1, "bare form is found");
        assert_eq!(marks[0].0, "loot");
        assert!(misuse.is_none());

        let (marks, misuse) = explicit_marks("replicate(1)", &fields);
        assert!(marks.is_empty());
        assert!(misuse.is_some(), "a non-field argument is a misuse");

        let (marks, misuse) = explicit_marks("replicate(self.other)", &fields);
        assert!(marks.is_empty());
        assert!(
            misuse.is_some(),
            "a field that does not replicate is a misuse"
        );

        let (marks, misuse) = explicit_marks("replicate(self.loot, 1)", &fields);
        assert!(marks.is_empty());
        assert!(misuse.is_some(), "two arguments is a misuse");
    }

    #[test]
    fn ignores_mutating_calls_whose_first_argument_is_not_a_field() {
        let fields = vec!["loot".to_owned()];
        let writes = collect("table.insert(other, 'x')\ntable.insert('nope')", &fields);
        assert!(writes.is_empty());
    }
}
