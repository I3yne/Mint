//! Line-preserving instrumentation of resolved reactive assignment statements.
use crate::invariant::Invariant;
use crate::{body::free_references, diagnostics::Span};
use full_moon::{
    ast::{Assignment, CompoundAssignment, Expression, Index, Prefix, Suffix, Var},
    node::Node,
    visitors::Visitor,
};
use std::collections::BTreeSet;

#[derive(Debug)]
pub struct Insertion {
    pub offset: usize,
    pub text: String,
    /// When set, the insertion *replaces* `offset..replace_end` rather than
    /// being inserted at `offset`. Only the replication intrinsic needs this,
    /// because it rewrites a whole call rather than adding around one.
    pub replace_end: Option<usize>,
}

struct Write {
    start: usize,
    end: usize,
    field: String,
    multiple: bool,
    dynamic: bool,
}
struct Collector<'a> {
    fields: &'a [String],
    free_root: BTreeSet<usize>,
    root: &'a str,
    prefix_len: usize,
    writes: Vec<Write>,
}
impl Collector<'_> {
    fn reactive_name(&self, var: &Var) -> Option<(String, bool)> {
        let Var::Expression(expr) = var else {
            return None;
        };
        let Prefix::Name(root) = expr.prefix() else {
            return None;
        };
        if root.token().to_string() != self.root
            || !self.free_root.contains(
                &root
                    .token()
                    .start_position()
                    .bytes()
                    .checked_sub(self.prefix_len)?,
            )
        {
            return None;
        }
        let suffixes = expr.suffixes().collect::<Vec<_>>();
        let [Suffix::Index(index)] = suffixes.as_slice() else {
            return None;
        };
        let field = match index {
            Index::Dot { name, .. } => name.token().to_string(),
            Index::Brackets { expression, .. } => {
                if let Expression::String(token) = expression.as_ref() {
                    if let full_moon::tokenizer::TokenType::StringLiteral { literal, .. } =
                        token.token().token_type()
                    {
                        let value = literal.to_string();
                        if value.contains('\\') {
                            return Some((String::new(), true));
                        }
                        value
                    } else {
                        return Some((String::new(), true));
                    }
                } else {
                    return Some((String::new(), true));
                }
            }
            _ => return Some((String::new(), true)),
        };
        self.fields.contains(&field).then_some((field, false))
    }
    fn add(&mut self, node: &impl Node, field: String, multiple: bool, dynamic: bool) {
        if let Some((start, end)) = node.range()
            && let (Some(start), Some(end)) = (
                start.bytes().checked_sub(self.prefix_len),
                end.bytes().checked_sub(self.prefix_len),
            )
        {
            self.writes.push(Write {
                start,
                end,
                field,
                multiple,
                dynamic,
            });
        }
    }
}
impl Visitor for Collector<'_> {
    fn visit_assignment(&mut self, assignment: &Assignment) {
        if let Some((field, dynamic)) = assignment
            .variables()
            .iter()
            .find_map(|var| self.reactive_name(var))
        {
            self.add(
                assignment,
                field,
                assignment.variables().len() != 1 || assignment.expressions().len() != 1,
                dynamic,
            );
        }
    }
    fn visit_compound_assignment(&mut self, assignment: &CompoundAssignment) {
        if let Some((field, dynamic)) = self.reactive_name(assignment.lhs()) {
            self.add(assignment, field, false, dynamic);
        }
    }
}

/// Errors contain the body byte offset of a multi-assignment. No text is reprinted.
pub fn instrument(
    body: &str,
    fields: &[String],
    enum_fields: &[(String, String)],
    debug: bool,
) -> Result<Vec<Insertion>, (usize, bool)> {
    instrument_for_root(body, fields, enum_fields, debug, "self")
}

/// Instrument writes to a lexically unshadowed receiver (`self` or a System).
pub fn instrument_for_root(
    body: &str,
    fields: &[String],
    enum_fields: &[(String, String)],
    debug: bool,
    root: &str,
) -> Result<Vec<Insertion>, (usize, bool)> {
    if fields.is_empty() {
        return Ok(vec![]);
    }
    let free_root = free_references(&format!("\n{body}"), &[], 1)
        .unwrap_or_default()
        .into_iter()
        .filter(|reference| reference.name == root && reference.location.line > 1)
        .map(|reference| {
            Span::at_line_column(body, reference.location.line - 1, reference.location.column).start
        })
        .collect();
    const PREFIX: &str = "local function __mint_reactive()\n";
    let ast =
        full_moon::parse(&format!("{PREFIX}{body}\nend")).invariant("resolved body already parsed");
    let mut collector = Collector {
        fields,
        free_root,
        root,
        prefix_len: PREFIX.len(),
        writes: Vec::new(),
    };
    collector.visit_ast(&ast);
    if let Some(write) = collector.writes.iter().find(|write| write.multiple) {
        return Err((write.start, false));
    }
    if let Some(write) = collector.writes.iter().find(|write| write.dynamic) {
        return Err((write.start, true));
    }
    let mut name = "__mint_old".to_owned();
    while body.contains(&name) {
        name.push('_');
    }
    let mut result = Vec::new();
    for write in collector.writes {
        let mut chars = write.field.chars();
        let signal = format!(
            "{}{}Changed",
            chars
                .next()
                .map(|c| c.to_ascii_uppercase())
                .unwrap_or_default(),
            chars.as_str()
        );
        let guard = format!("__reactive_{}", write.field);
        let warning = if debug {
            format!("warn(\"Mint: suppressed reentrant {signal}\")")
        } else {
            "".to_owned()
        };
        result.push(Insertion {
            offset: write.start,
            text: format!("do local {name} = {root}.{}; ", write.field),
            replace_end: None,
        });
        let old_value = enum_fields
            .iter()
            .find(|(field, _)| field == &write.field)
            .map_or_else(|| name.clone(), |(_, ty)| format!("{name} :: {ty}"));
        result.push(Insertion { offset: write.end, text: format!("; if {root}.{field} ~= {name} then if rawget({root} :: any, \"{guard}\") then {warning} else {root}.{signal}:Fire({root}.{field}, {old_value}) end end end", field = write.field), replace_end: None });
    }
    result.sort_by_key(|insert| insert.offset);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::{instrument, instrument_for_root};
    #[test]
    fn instruments_only_unshadowed_system_receiver() {
        let fields = vec!["health".to_owned()];
        let body =
            "Score.health += 1\ndo local Score = {} Score.health = 3 end\nScore['health'] = 4\n";
        let inserts = instrument_for_root(body, &fields, &[], false, "Score").unwrap();
        assert_eq!(inserts.len(), 4);
        assert!(
            inserts
                .iter()
                .any(|insert| insert.text.contains("Score.HealthChanged:Fire"))
        );
        assert!(
            instrument_for_root("Score[key] = 1", &fields, &[], false, "Score")
                .unwrap_err()
                .1
        );
    }
    #[test]
    fn instruments_only_unshadowed_self_and_named_indexes() {
        let fields = vec!["health".to_owned()];
        let body = "self.health += 1\ndo local self = {} self.health = 3 end\nself['health'] = 4\n";
        assert_eq!(instrument(body, &fields, &[], false).unwrap().len(), 4);
        assert!(
            !instrument("self.health, x = 1, 2", &fields, &[], false)
                .unwrap_err()
                .1
        );
        assert!(
            instrument("self[key] = 1", &fields, &[], false)
                .unwrap_err()
                .1
        );
    }
}
