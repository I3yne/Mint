//! A deliberately limited vertical slice for self-contained classes.
//! Unsupported features are rejected rather than silently miscompiled.
use crate::invariant::Invariant;
use crate::{
    body::{
        ParamSpec, ResolveContext, SourceLocation, prepass, resolve_body_with_context_edits,
        resolve_body_with_methods,
    },
    config::Side,
    diagnostics::{Diagnostic, Diagnostics, Result, Span},
    lexer::tokenize,
    schema::{Field, MethodKind, Parameter},
    skeleton::{ParsedClass, parse_class},
};
use std::path::Path;

mod component;
mod system;
pub use component::ComponentImport;
pub use system::filtered_alias_unused_artefact;

struct Edit {
    start: usize,
    end: usize,
    text: String,
    mapping: Option<Vec<usize>>,
}

struct EditBuilder {
    start: usize,
    cursor: usize,
    text: String,
    mapping: Vec<usize>,
}

impl EditBuilder {
    fn new(start: usize) -> Self {
        Self {
            start,
            cursor: start,
            text: String::new(),
            mapping: Vec::new(),
        }
    }

    fn advance_newlines(&mut self, source: &str, target: usize) {
        let to = target.max(self.cursor);
        for (rel, b) in source.as_bytes()[self.cursor..to].iter().enumerate() {
            if *b == b'\n' {
                self.text.push('\n');
                self.mapping.push(self.cursor + rel);
            }
        }
        self.cursor = to;
    }

    fn push_gen(&mut self, at: usize, text: &str) {
        self.text.push_str(text);
        self.mapping.extend(std::iter::repeat_n(at, text.len()));
    }

    fn push_verbatim(&mut self, source: &str, range: std::ops::Range<usize>) {
        self.advance_newlines(source, range.start);
        self.text.push_str(&source[range.clone()]);
        self.mapping.extend(range.clone());
        self.cursor = range.end;
    }

    fn push_resolved(&mut self, source: &str, range: std::ops::Range<usize>, resolved: &str) {
        self.advance_newlines(source, range.start);
        let raw = &source[range.clone()];
        let src_lines: Vec<&str> = raw.split('\n').collect();
        let res_lines: Vec<&str> = resolved.split('\n').collect();
        let mut src_offset = range.start;
        for (idx, (s_line, r_line)) in src_lines.iter().zip(&res_lines).enumerate() {
            if idx > 0 {
                self.text.push('\n');
                self.mapping.push(src_offset - 1);
            }
            self.text.push_str(r_line);
            for col_byte in 0..r_line.len() {
                let mapped = if s_line.is_empty() {
                    src_offset
                } else {
                    src_offset + col_byte.min(s_line.len() - 1)
                };
                self.mapping.push(mapped);
            }
            src_offset += s_line.len() + 1;
        }
        self.cursor = range.end;
    }

    fn finish(mut self, source: &str, end: usize) -> Edit {
        self.advance_newlines(source, end);
        Edit {
            start: self.start,
            end,
            text: self.text,
            mapping: Some(self.mapping),
        }
    }
}

fn erase_range_edit(source: &str, range: std::ops::Range<usize>) -> Edit {
    if !source[range.clone()].contains('\n') {
        Edit {
            start: range.start,
            end: range.end,
            text: String::new(),
            mapping: None,
        }
    } else {
        EditBuilder::new(range.start).finish(source, range.end)
    }
}

fn signal_edit_and_types(
    source: &str,
    signal_idx: usize,
    signal_name: &str,
    params: &[Parameter],
    range: Option<&std::ops::Range<usize>>,
    param_spans: &[crate::skeleton::ParamSpan],
    optional_for_defaults: bool,
) -> (Option<Edit>, String) {
    let default_types = || {
        params
            .iter()
            .map(|p| {
                if optional_for_defaults {
                    parameter_type(p)
                } else {
                    p.type_name.as_deref().unwrap_or("any").to_owned()
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    let Some(r) = range else {
        return (None, default_types());
    };
    if !source[r.clone()].contains('\n') {
        return (
            Some(Edit {
                start: r.start,
                end: r.end,
                text: String::new(),
                mapping: None,
            }),
            default_types(),
        );
    }
    let mut b = EditBuilder::new(r.start);
    let mut types = Vec::with_capacity(params.len());
    for (pi, p) in params.iter().enumerate() {
        if let Some(tr) = param_spans.get(pi).and_then(|ps| ps.type_range.clone()) {
            let alias = format!("__mint_sig_{signal_idx}_{signal_name}_{pi}");
            b.advance_newlines(source, tr.start);
            b.push_gen(tr.start, &format!("type {alias} = "));
            b.push_verbatim(source, tr);
            b.push_gen(b.cursor, "; ");
            if optional_for_defaults
                && p.default.is_some()
                && !p.type_name.as_deref().unwrap_or("").ends_with('?')
            {
                types.push(format!("{alias}?"));
            } else {
                types.push(alias);
            }
        } else if optional_for_defaults {
            types.push(parameter_type(p));
        } else {
            types.push(p.type_name.as_deref().unwrap_or("any").to_owned());
        }
    }
    (Some(b.finish(source, r.end)), types.join(", "))
}

struct MultilineFnEpilogue {
    params: Vec<Parameter>,
    returns: Option<String>,
    pack_alias: Option<(String, bool)>,
    epilogue_check: Option<String>,
}

impl MultilineFnEpilogue {
    fn format_method(&self, method_name: &str, self_ty: Option<&str>) -> String {
        if let Some((alias, generic_self)) = &self.pack_alias {
            if *generic_self {
                let s = self_ty.unwrap_or("any");
                return format!("{method_name}: {alias}<{s}>");
            }
            return format!("{method_name}: {alias}");
        }
        let args = param_decl(&self.params);
        let ret = self.returns.as_deref().unwrap_or("()");
        if let Some(s) = self_ty {
            let comma = if args.is_empty() { "" } else { ", " };
            format!("{method_name}: (self: {s}{comma}{args}) -> {ret}")
        } else {
            format!("{method_name}: ({args}) -> {ret}")
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build_multiline_fn_header<F>(
    source: &str,
    function_index: usize,
    f: &crate::skeleton::FunctionDecl,
    effective_params: &[Parameter],
    fn_target: &str,
    self_internal_ty: Option<&str>,
    trailing_stmt: &str,
    mut resolve_default: F,
) -> Result<(Edit, MultilineFnEpilogue)>
where
    F: FnMut(&str, usize, usize) -> Result<String>,
{
    let mut b = EditBuilder::new(f.header.start);
    let clean_name: String = f
        .name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    let fn_tag = format!("{function_index}_{clean_name}");
    let mut sig_params = effective_params.to_vec();
    let mut schema_params = f.params.clone();
    let mut defaults = String::new();
    for (i, p) in f.params.iter().enumerate() {
        if let Some(tr) = f.param_spans.get(i).and_then(|ps| ps.type_range.clone()) {
            let alias = format!("__mint_mp_{fn_tag}_{i}");
            b.advance_newlines(source, tr.start);
            b.push_gen(tr.start, &format!("type {alias} = "));
            b.push_verbatim(source, tr);
            b.push_gen(b.cursor, "; ");
            sig_params[i].type_name = Some(alias.clone());
            schema_params[i].type_name = Some(alias);
        }
        if let Some(dr) = f.param_spans.get(i).and_then(|ps| ps.default_range.clone()) {
            let def_line = Span::new(source, dr.start, dr.start).line;
            let resolved = resolve_default(&source[dr.clone()], dr.start, def_line)?;
            let def_fn = format!("__mint_md_{fn_tag}_{i}");
            let mut helper_decls = Vec::new();
            let mut helper_args = Vec::new();
            if let Some(self_ty) = self_internal_ty {
                helper_decls.push(format!("self: {self_ty}"));
                helper_args.push("self".to_owned());
            }
            for (sp, fp) in sig_params[..i].iter().zip(&f.params[..i]) {
                let pk_ty = sp.type_name.as_deref().unwrap_or("any");
                helper_decls.push(format!("{}: {pk_ty}", fp.name));
                helper_args.push(fp.name.clone());
            }
            let def_ret = sig_params[i]
                .type_name
                .as_deref()
                .map(|ty| format!(": {ty}"))
                .unwrap_or_default();
            b.advance_newlines(source, dr.start);
            b.push_gen(
                dr.start,
                &format!(
                    "local function {def_fn}({}){def_ret} return ",
                    helper_decls.join(", ")
                ),
            );
            b.push_resolved(source, dr, &resolved);
            b.push_gen(b.cursor, " end; ");
            let arg = argument_name(&sig_params, i);
            let ty = sig_params[i].type_name.as_deref().unwrap_or("any");
            defaults.push_str(&format!(
                " if {arg} == nil then {arg} = {def_fn}({}) end; local {}: {ty} = {arg} :: {ty};",
                helper_args.join(", "),
                p.name
            ));
        }
    }
    let mut fn_ret_annot = String::new();
    let mut schema_ret = f.returns.clone();
    let mut pack_alias = None;
    let mut epilogue_check = None;
    if let Some(rr) = &f.return_range {
        let compact_ret = f.returns.as_deref().unwrap_or("()");
        if crate::skeleton::is_valid_luau_type(compact_ret) {
            let ret_alias = format!("__mint_mr_{fn_tag}");
            b.advance_newlines(source, rr.start);
            b.push_gen(rr.start, &format!("type {ret_alias} = "));
            b.push_verbatim(source, rr.clone());
            b.push_gen(rr.end, "; ");
            fn_ret_annot = format!(": {ret_alias}");
            schema_ret = Some(ret_alias);
        } else {
            let msig_alias = format!("__mint_msig_{fn_tag}");
            let param_part = param_decl(&schema_params);
            if let Some(self_ty) = self_internal_ty {
                let comma = if param_part.is_empty() { "" } else { ", " };
                b.advance_newlines(source, rr.start);
                b.push_gen(
                    rr.start,
                    &format!("type {msig_alias}<__S> = (self: __S{comma}{param_part}) -> "),
                );
                b.push_verbatim(source, rr.clone());
                b.push_gen(rr.end, "; ");
                pack_alias = Some((msig_alias.clone(), true));
                if self_ty != "any" {
                    epilogue_check = Some(format!(
                        "local ___chk_{fn_tag}: {msig_alias}<{self_ty}> = {fn_target}\n"
                    ));
                }
            } else {
                b.advance_newlines(source, rr.start);
                b.push_gen(rr.start, &format!("type {msig_alias} = ({param_part}) -> "));
                b.push_verbatim(source, rr.clone());
                b.push_gen(rr.end, "; ");
                pack_alias = Some((msig_alias.clone(), false));
                epilogue_check = Some(format!(
                    "local ___chk_{fn_tag}: {msig_alias} = {fn_target}\n"
                ));
            }
        }
    } else if let Some(ret) = &f.returns {
        fn_ret_annot = format!(": {ret}");
    }
    let sig_decl = signature_decl(&sig_params);
    let full_params = if let Some(self_ty) = self_internal_ty {
        let comma = if sig_decl.is_empty() { "" } else { ", " };
        format!("self: {self_ty}{comma}{sig_decl}")
    } else {
        sig_decl
    };
    let final_line =
        format!("function {fn_target}({full_params}){fn_ret_annot}{defaults}{trailing_stmt}");
    b.advance_newlines(source, f.header.end);
    b.push_gen(f.header.end, &final_line);
    Ok((
        b.finish(source, f.header.end),
        MultilineFnEpilogue {
            params: schema_params,
            returns: schema_ret,
            pack_alias,
            epilogue_check,
        },
    ))
}
fn err(
    path: &Path,
    source: &str,
    span: Span,
    code: &'static str,
    msg: impl Into<String>,
    fix: &str,
) -> Diagnostics {
    Diagnostic::error(code, path, source, span, msg, fix).into()
}
fn expression(text: &str) -> Option<full_moon::ast::Expression> {
    use full_moon::ast::LastStmt;
    let ast = full_moon::parse(&format!("return {text}")).ok()?;
    let LastStmt::Return(ret) = ast.nodes().last_stmt()? else {
        return None;
    };
    if ret.returns().len() != 1 {
        return None;
    }
    ret.returns().iter().next().cloned()
}
fn dot_name(
    prefix: &full_moon::ast::Prefix,
    suffix: &full_moon::ast::Suffix,
) -> Option<(String, String)> {
    use full_moon::ast::{Index, Prefix, Suffix};
    match (prefix, suffix) {
        (Prefix::Name(root), Suffix::Index(Index::Dot { name, .. })) => {
            Some((root.token().to_string(), name.token().to_string()))
        }
        _ => None,
    }
}
fn literal(expression: &full_moon::ast::Expression) -> bool {
    use full_moon::ast::Expression;
    match expression {
        Expression::Number(_) | Expression::String(_) => true,
        Expression::Symbol(s) => matches!(s.token().to_string().as_str(), "true" | "false" | "nil"),
        Expression::UnaryOperator { unop, expression } => {
            unop.to_string().trim() == "-" && matches!(**expression, Expression::Number(_))
        }
        _ => false,
    }
}
pub(crate) fn constant_initializer(text: &str, enums: &[(String, Vec<String>)]) -> bool {
    let Some(value) = expression(text) else {
        return false;
    };
    if literal(&value) {
        return true;
    }
    if let full_moon::ast::Expression::Var(full_moon::ast::Var::Expression(var)) = value {
        let suffixes = var.suffixes().collect::<Vec<_>>();
        if let [suffix] = suffixes.as_slice()
            && let Some((name, member)) = dot_name(var.prefix(), suffix)
        {
            return enums
                .iter()
                .any(|(enum_name, variants)| enum_name == &name && variants.contains(&member));
        }
    }
    false
}

fn instance_class_exists(class: &str) -> bool {
    static CLASSES: std::sync::OnceLock<std::collections::BTreeSet<String>> =
        std::sync::OnceLock::new();
    CLASSES
        .get_or_init(|| {
            let data: serde_json::Value =
                serde_json::from_str(include_str!("../../../data/instance-classes.json"))
                    .invariant("generated classes JSON");
            data["classes"]
                .as_array()
                .invariant("classes array")
                .iter()
                .filter_map(|item| item.as_str())
                .map(str::to_owned)
                .collect()
        })
        .contains(class)
}
pub(crate) fn infer_type(
    expr: &str,
    project_classes: &[&str],
    local_type_aliases: &[String],
) -> Option<String> {
    infer_type_with_enums(expr, project_classes, local_type_aliases, &[])
}

pub(crate) fn infer_type_with_enums(
    expr: &str,
    project_classes: &[&str],
    local_type_aliases: &[String],
    project_enums: &[(String, Vec<String>)],
) -> Option<String> {
    let parsed = expression(expr)?;
    infer_type_expr(
        &parsed,
        project_classes,
        local_type_aliases,
        project_enums,
        0,
    )
}

pub(crate) fn infer_type_expr(
    expression: &full_moon::ast::Expression,
    project_classes: &[&str],
    local_type_aliases: &[String],
    project_enums: &[(String, Vec<String>)],
    depth: usize,
) -> Option<String> {
    use full_moon::ast::{BinOp, Call, Expression, Field, FunctionArgs, Suffix, UnOp, Var};
    if depth > 8 {
        return None;
    }
    match expression {
        Expression::Parentheses { expression, .. } => infer_type_expr(
            expression,
            project_classes,
            local_type_aliases,
            project_enums,
            depth + 1,
        ),
        Expression::Number(_) => Some("number".into()),
        Expression::String(_) | Expression::InterpolatedString(_) => Some("string".into()),
        Expression::Symbol(s) if matches!(s.token().to_string().trim(), "true" | "false") => {
            Some("boolean".into())
        }
        Expression::TypeAssertion { type_assertion, .. } => {
            let raw = type_assertion.cast_to().to_string();
            let clean = raw.split_whitespace().collect::<Vec<_>>().join(" ");
            let trimmed = clean.trim();
            if trimmed.is_empty() || matches!(trimmed, "any" | "unknown") {
                None
            } else {
                Some(trimmed.to_owned())
            }
        }
        Expression::UnaryOperator {
            unop,
            expression: inner,
        } => match unop {
            UnOp::Minus(_) => (infer_type_expr(
                inner,
                project_classes,
                local_type_aliases,
                project_enums,
                depth + 1,
            )
            .as_deref()
                == Some("number"))
            .then(|| "number".into()),
            UnOp::Not(_) => Some("boolean".into()),
            UnOp::Hash(_) => {
                let inner_unwrapped = match inner.as_ref() {
                    Expression::Parentheses { expression, .. } => expression.as_ref(),
                    other => other,
                };
                if matches!(
                    inner_unwrapped,
                    Expression::String(_)
                        | Expression::InterpolatedString(_)
                        | Expression::TableConstructor(_)
                ) {
                    Some("number".into())
                } else {
                    None
                }
            }
            _ => None,
        },
        Expression::BinaryOperator { lhs, binop, rhs } => match binop {
            BinOp::Plus(_)
            | BinOp::Minus(_)
            | BinOp::Star(_)
            | BinOp::Slash(_)
            | BinOp::DoubleSlash(_)
            | BinOp::Percent(_)
            | BinOp::Caret(_) => {
                let l = infer_type_expr(
                    lhs,
                    project_classes,
                    local_type_aliases,
                    project_enums,
                    depth + 1,
                )?;
                let r = infer_type_expr(
                    rhs,
                    project_classes,
                    local_type_aliases,
                    project_enums,
                    depth + 1,
                )?;
                (l == "number" && r == "number").then(|| "number".into())
            }
            BinOp::TwoDots(_) => {
                let l = infer_type_expr(
                    lhs,
                    project_classes,
                    local_type_aliases,
                    project_enums,
                    depth + 1,
                )?;
                let r = infer_type_expr(
                    rhs,
                    project_classes,
                    local_type_aliases,
                    project_enums,
                    depth + 1,
                )?;
                (matches!(l.as_str(), "string" | "number")
                    && matches!(r.as_str(), "string" | "number"))
                .then(|| "string".into())
            }
            BinOp::TwoEqual(_) | BinOp::TildeEqual(_) => Some("boolean".into()),
            BinOp::LessThan(_)
            | BinOp::LessThanEqual(_)
            | BinOp::GreaterThan(_)
            | BinOp::GreaterThanEqual(_) => {
                let l = infer_type_expr(
                    lhs,
                    project_classes,
                    local_type_aliases,
                    project_enums,
                    depth + 1,
                )?;
                let r = infer_type_expr(
                    rhs,
                    project_classes,
                    local_type_aliases,
                    project_enums,
                    depth + 1,
                )?;
                ((l == "number" && r == "number") || (l == "string" && r == "string"))
                    .then(|| "boolean".into())
            }
            BinOp::And(_) | BinOp::Or(_) => {
                let l = infer_type_expr(
                    lhs,
                    project_classes,
                    local_type_aliases,
                    project_enums,
                    depth + 1,
                )?;
                let r = infer_type_expr(
                    rhs,
                    project_classes,
                    local_type_aliases,
                    project_enums,
                    depth + 1,
                )?;
                (l == r && !l.ends_with('?')).then_some(l)
            }
            _ => None,
        },
        Expression::IfExpression(if_expr) => {
            let first = infer_type_expr(
                if_expr.if_expression(),
                project_classes,
                local_type_aliases,
                project_enums,
                depth + 1,
            )?;
            if let Some(else_ifs) = if_expr.else_if_expressions() {
                for branch in else_ifs {
                    let branch_ty = infer_type_expr(
                        branch.expression(),
                        project_classes,
                        local_type_aliases,
                        project_enums,
                        depth + 1,
                    )?;
                    if branch_ty != first {
                        return None;
                    }
                }
            }
            let else_ty = infer_type_expr(
                if_expr.else_expression(),
                project_classes,
                local_type_aliases,
                project_enums,
                depth + 1,
            )?;
            (else_ty == first).then_some(first)
        }
        Expression::TableConstructor(table) => {
            let fields: Vec<&Field> = table.fields().iter().collect();
            if fields.is_empty() {
                return None;
            }
            if fields.iter().all(|f| matches!(f, Field::NoKey(_))) {
                let mut elem_ty: Option<String> = None;
                for field in &fields {
                    let Field::NoKey(item) = field else {
                        return None;
                    };
                    let t = infer_type_expr(
                        item,
                        project_classes,
                        local_type_aliases,
                        project_enums,
                        depth + 1,
                    )?;
                    match &elem_ty {
                        None => elem_ty = Some(t),
                        Some(prev) if prev == &t => {}
                        Some(_) => return None,
                    }
                }
                return elem_ty.map(|t| format!("{{{t}}}"));
            }
            fn identifier_entry(field: &Field) -> Option<(String, &Expression)> {
                match field {
                    Field::NameKey { key, value, .. } => {
                        let k = key.token().to_string().trim().to_owned();
                        crate::config::valid_identifier(&k).then_some((k, value.as_ref()))
                    }
                    Field::ExpressionKey { key, value, .. } => {
                        let Expression::String(tok) = key.as_ref() else {
                            return None;
                        };
                        let raw = tok.token().to_string();
                        let unquoted = raw
                            .strip_prefix('"')
                            .and_then(|s| s.strip_suffix('"'))
                            .or_else(|| {
                                raw.strip_prefix('\'').and_then(|s| s.strip_suffix('\''))
                            })?;
                        crate::config::valid_identifier(unquoted)
                            .then(|| (unquoted.to_owned(), value.as_ref()))
                    }
                    _ => None,
                }
            }
            if fields.iter().all(|f| identifier_entry(f).is_some()) {
                let mut entries: Vec<(String, String)> = Vec::with_capacity(fields.len());
                for field in &fields {
                    let (k, value) = identifier_entry(field)?;
                    if entries.iter().any(|(existing, _)| existing == &k) {
                        return None;
                    }
                    let v = infer_type_expr(
                        value,
                        project_classes,
                        local_type_aliases,
                        project_enums,
                        depth + 1,
                    )?;
                    entries.push((k, v));
                }
                entries.sort_by(|a, b| a.0.cmp(&b.0));
                let inner = entries
                    .into_iter()
                    .map(|(k, v)| format!("{k}: {v}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                return Some(format!("{{ {inner} }}"));
            }
            if fields
                .iter()
                .all(|f| matches!(f, Field::ExpressionKey { .. }))
            {
                let mut key_ty: Option<String> = None;
                let mut val_ty: Option<String> = None;
                for field in &fields {
                    let Field::ExpressionKey { key, value, .. } = field else {
                        return None;
                    };
                    let k = infer_type_expr(
                        key,
                        project_classes,
                        local_type_aliases,
                        project_enums,
                        depth + 1,
                    )?;
                    let v = infer_type_expr(
                        value,
                        project_classes,
                        local_type_aliases,
                        project_enums,
                        depth + 1,
                    )?;
                    match &key_ty {
                        None => key_ty = Some(k),
                        Some(prev) if prev == &k => {}
                        Some(_) => return None,
                    }
                    match &val_ty {
                        None => val_ty = Some(v),
                        Some(prev) if prev == &v => {}
                        Some(_) => return None,
                    }
                }
                let k = key_ty?;
                let v = val_ty?;
                if k == "number" {
                    return Some(format!("{{{v}}}"));
                }
                if !k.starts_with('{') {
                    return Some(format!("{{ [{k}]: {v} }}"));
                }
                return None;
            }
            None
        }
        Expression::Var(Var::Expression(v)) => {
            let suffixes: Vec<_> = v.suffixes().collect();
            if let [dot] = suffixes.as_slice() {
                let (root, prop) = dot_name(v.prefix(), dot)?;
                match (root.as_str(), prop.as_str()) {
                    ("Vector3", "zero" | "one" | "xAxis" | "yAxis" | "zAxis")
                    | ("Vector2", "zero" | "one" | "xAxis" | "yAxis")
                    | ("CFrame", "identity") => Some(root),
                    ("math", "huge" | "pi") => Some("number".into()),
                    _ if project_enums.iter().any(|(enum_name, variants)| {
                        enum_name == &root && variants.contains(&prop)
                    }) =>
                    {
                        if local_type_aliases.contains(&root) {
                            Some(format!("{root}.{root}"))
                        } else {
                            Some(root)
                        }
                    }
                    _ => None,
                }
            } else {
                None
            }
        }
        Expression::FunctionCall(call) => {
            let suffixes: Vec<_> = call.suffixes().collect();
            if let [dot, Suffix::Call(Call::AnonymousCall(args))] = suffixes.as_slice() {
                let (root, method) = dot_name(call.prefix(), dot)?;
                match (root.as_str(), method.as_str()) {
                    ("Vector3", "new" | "fromNormalId" | "fromAxis")
                    | ("Vector2" | "UDim" | "NumberRange" | "Rect" | "Region3" | "Ray", "new")
                    | ("RaycastParams" | "OverlapParams" | "TweenInfo" | "Random", "new")
                    | ("NumberSequence" | "ColorSequence", "new")
                    | (
                        "CFrame",
                        "new" | "Angles" | "fromEulerAnglesXYZ" | "fromEulerAnglesYXZ"
                        | "fromAxisAngle" | "fromMatrix" | "lookAt" | "lookAlong",
                    )
                    | ("UDim2", "new" | "fromScale" | "fromOffset")
                    | ("Color3", "new" | "fromRGB" | "fromHSV" | "fromHex")
                    | ("BrickColor", "new" | "palette" | "random") => Some(root),
                    (class, "new") if project_classes.contains(&class) => {
                        if local_type_aliases.contains(&root) {
                            Some(format!("{root}.{root}"))
                        } else {
                            Some(root)
                        }
                    }
                    ("Instance", "new") => {
                        let FunctionArgs::Parentheses { arguments, .. } = args.as_ref() else {
                            return None;
                        };
                        if !(1..=2).contains(&arguments.len()) {
                            return None;
                        }
                        let Expression::String(token) = arguments.iter().next()? else {
                            return None;
                        };
                        let text = token.token().to_string();
                        let class = text
                            .strip_prefix('"')
                            .and_then(|s| s.strip_suffix('"'))
                            .or_else(|| {
                                text.strip_prefix('\'').and_then(|s| s.strip_suffix('\''))
                            })?;
                        instance_class_exists(class).then(|| class.to_owned())
                    }
                    ("table", "create") => {
                        let FunctionArgs::Parentheses { arguments, .. } = args.as_ref() else {
                            return None;
                        };
                        if arguments.len() != 2 {
                            return None;
                        }
                        let mut iter = arguments.iter();
                        let _count = iter.next()?;
                        let fill = iter.next()?;
                        let elem = infer_type_expr(
                            fill,
                            project_classes,
                            local_type_aliases,
                            project_enums,
                            depth + 1,
                        )?;
                        Some(format!("{{{elem}}}"))
                    }
                    (
                        "math",
                        "abs" | "acos" | "asin" | "atan" | "atan2" | "ceil" | "clamp" | "cos"
                        | "cosh" | "deg" | "exp" | "floor" | "fmod" | "ldexp" | "log" | "log10"
                        | "max" | "min" | "noise" | "pow" | "rad" | "random" | "round" | "sign"
                        | "sin" | "sinh" | "sqrt" | "tan" | "tanh",
                    ) => Some("number".into()),
                    (
                        "string",
                        "char" | "format" | "lower" | "rep" | "reverse" | "sub" | "upper",
                    ) => Some("string".into()),
                    ("string", "len") => Some("number".into()),
                    _ => None,
                }
            } else if let [Suffix::Call(Call::AnonymousCall(args))] = suffixes.as_slice()
                && let full_moon::ast::Prefix::Name(tok) = call.prefix()
                && matches!(args.as_ref(), FunctionArgs::Parentheses { arguments, .. } if !arguments.is_empty())
            {
                match tok.token().to_string().trim() {
                    "tostring" => Some("string".into()),
                    "tonumber" => Some("number?".into()),
                    _ => None,
                }
            } else {
                None
            }
        }
        _ => None,
    }
}
fn inline_default(expr: &str) -> bool {
    if expr.contains('\n') {
        return false;
    }
    use full_moon::ast::{Call, Expression, FunctionArgs, Suffix, Var};
    let Some(value) = expression(expr) else {
        return false;
    };
    if literal(&value) {
        return true;
    }
    match value {
        Expression::Var(Var::Expression(v)) => {
            let suffixes: Vec<_> = v.suffixes().collect();
            if let [dot] = suffixes.as_slice() {
                matches!(
                    dot_name(v.prefix(), dot)
                        .as_ref()
                        .map(|(a, b)| (a.as_str(), b.as_str())),
                    Some(("Vector3" | "Vector2", "zero" | "one") | ("CFrame", "identity"))
                )
            } else {
                false
            }
        }
        Expression::FunctionCall(call) => {
            let suffixes: Vec<_> = call.suffixes().collect();
            if let [dot, Suffix::Call(Call::AnonymousCall(args))] = suffixes.as_slice() {
                let allowed = matches!(
                    dot_name(call.prefix(), dot)
                        .as_ref()
                        .map(|(a, b)| (a.as_str(), b.as_str())),
                    Some(("Vector3" | "Vector2" | "Color3", "new"))
                );
                if let FunctionArgs::Parentheses { arguments, .. } = args.as_ref() {
                    allowed && arguments.iter().all(literal)
                } else {
                    false
                }
            } else {
                false
            }
        }
        _ => false,
    }
}
fn parameter_type(p: &Parameter) -> String {
    let t = p.type_name.as_deref().unwrap_or("any");
    if p.default.is_some() && !t.ends_with('?') {
        format!("{t}?")
    } else {
        t.into()
    }
}
fn param_decl(params: &[Parameter]) -> String {
    params
        .iter()
        .map(|p| format!("{}: {}", p.name, parameter_type(p)))
        .collect::<Vec<_>>()
        .join(", ")
}
fn argument_name(params: &[Parameter], index: usize) -> String {
    if params[index].default.is_none() {
        return params[index].name.clone();
    }
    let mut name = format!("__mint_arg_{index}");
    while params.iter().any(|p| p.name == name) {
        name.push('_');
    }
    name
}
fn signature_decl(params: &[Parameter]) -> String {
    params
        .iter()
        .enumerate()
        .map(|(i, p)| format!("{}: {}", argument_name(params, i), parameter_type(p)))
        .collect::<Vec<_>>()
        .join(", ")
}

fn reactive_signal_name(field: &str) -> String {
    let mut chars = field.chars();
    format!(
        "{}{}Changed",
        chars
            .next()
            .map(|c| c.to_ascii_uppercase())
            .unwrap_or_default(),
        chars.as_str()
    )
}

fn properties(fields: &[Field], types: &[String], private: bool, read_modifier: bool) -> String {
    fields
        .iter()
        .zip(types)
        .filter(|(f, _)| f.private == private && !f.is_static)
        .map(|(f, t)| {
            format!(
                "{}{}: {}",
                if !private && f.reactive && read_modifier {
                    "read "
                } else {
                    ""
                },
                f.name,
                t
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

pub(crate) fn file_locals(class: &ParsedClass, source: &str) -> Vec<String> {
    file_locals_before(class, source, usize::MAX)
}
pub(crate) fn file_locals_before(class: &ParsedClass, source: &str, offset: usize) -> Vec<String> {
    let mut names = Vec::new();
    for range in &class.passthrough {
        if range.end > offset {
            continue;
        }
        if let Ok(ast) = full_moon::parse(&source[range.clone()]) {
            for statement in ast.nodes().stmts() {
                match statement {
                    full_moon::ast::Stmt::LocalAssignment(a) => {
                        names.extend(a.names().iter().map(|n| n.token().to_string()))
                    }
                    full_moon::ast::Stmt::LocalFunction(f) => {
                        names.push(f.name().token().to_string())
                    }
                    full_moon::ast::Stmt::ConstAssignment(a) => {
                        names.extend(a.names().iter().map(|n| n.token().to_string()))
                    }
                    full_moon::ast::Stmt::ConstFunction(f) => {
                        names.push(f.name().token().to_string())
                    }
                    _ => {}
                }
            }
        }
    }
    names
}
pub(crate) fn file_type_aliases(class: &ParsedClass, source: &str) -> Vec<String> {
    let mut aliases = Vec::new();
    for range in &class.passthrough {
        if let Ok(ast) = full_moon::parse(&source[range.clone()]) {
            for statement in ast.nodes().stmts() {
                match statement {
                    full_moon::ast::Stmt::TypeDeclaration(t) => {
                        aliases.push(t.type_name().token().to_string())
                    }
                    full_moon::ast::Stmt::ExportedTypeDeclaration(t) => {
                        aliases.push(t.type_declaration().type_name().token().to_string())
                    }
                    _ => {}
                }
            }
        }
    }
    aliases
}
/// Globals for a body being resolved. `replicate` is only defined inside a
/// class that replicates: elsewhere it stays an ordinary unknown name, so the
/// intrinsic cannot quietly capture a name a project was already using.
fn known_globals_for(replicated: bool) -> std::borrow::Cow<'static, [String]> {
    if !replicated {
        return std::borrow::Cow::Borrowed(known_globals().as_slice());
    }
    static WITH_REPLICATE: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    std::borrow::Cow::Borrowed(
        WITH_REPLICATE
            .get_or_init(|| {
                let mut names = known_globals().clone();
                names.push("replicate".to_owned());
                names
            })
            .as_slice(),
    )
}

pub(crate) fn known_globals() -> &'static Vec<String> {
    static GLOBALS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    GLOBALS.get_or_init(|| {
        let data: serde_json::Value =
            serde_json::from_str(include_str!("../../../data/reserved-globals.json"))
                .invariant("generated globals JSON");
        let mut names: Vec<String> = data["names"]
            .as_array()
            .invariant("names array")
            .iter()
            .filter_map(|v| v.as_str())
            .map(str::to_owned)
            .collect();
        names.extend(
            [
                "assert",
                "error",
                "getmetatable",
                "setmetatable",
                "ipairs",
                "pairs",
                "next",
                "pcall",
                "xpcall",
                "print",
                "rawequal",
                "rawget",
                "rawset",
                "select",
                "tonumber",
                "tostring",
                "unpack",
                "math",
                "string",
                "table",
                "coroutine",
                "bit32",
                "buffer",
                "os",
                "utf8",
                "debug",
                "vector",
                "_VERSION",
                "gcinfo",
                "newproxy",
            ]
            .into_iter()
            .map(str::to_owned),
        );
        names.sort();
        names.dedup();
        names
    })
}

fn resolve_expression(
    path: &Path,
    source: &str,
    base: usize,
    line: usize,
    value: &str,
    context: &ResolveContext<'_>,
) -> Result<String> {
    let lowered = prepass::transform(path, value, source, base)?;
    let expression_body = format!("\nreturn {}", lowered.text);
    let (resolved, _) = resolve_body_with_context_edits(&expression_body, context, &[], line)
        .map_err(|errors| {
            Diagnostics(
                errors
                    .into_iter()
                    .map(|d| {
                        let rel_line = d.location.line.saturating_sub(line).max(1);
                        let column = if rel_line == 1 {
                            d.location.column.saturating_sub("return ".len()).max(1)
                        } else {
                            d.location.column.max(1)
                        };
                        let span = lowered.original_span(source, base, rel_line, column);
                        Diagnostic::error(
                            d.code,
                            path,
                            source,
                            span,
                            d.message,
                            "use a valid expression visible in this context",
                        )
                    })
                    .collect(),
            )
        })?;
    let prefix = format!(
        "{}local function __mint_body() \nreturn ",
        "\n".repeat(line.saturating_sub(1))
    );
    Ok(resolved
        .strip_prefix(&prefix)
        .and_then(|s| s.strip_suffix("\nend\n"))
        .invariant("resolver preserves expression wrapper")
        .to_owned())
}

/// Warn when a non-optional instance field has neither a default nor a
/// syntactically visible assignment in its own `_init` body.
fn visible_narrow_types<'a>(
    class: &ParsedClass,
    source: &str,
    offset: usize,
    types: &[&'a str],
) -> Vec<&'a str> {
    let locals = file_locals_before(class, source, offset);
    let aliases = file_type_aliases(class, source);
    types
        .iter()
        .copied()
        .filter(|name| {
            !locals.iter().any(|local| local == name)
                && !aliases.iter().any(|alias| alias == name)
                && !class
                    .header
                    .schema
                    .fields
                    .iter()
                    .any(|field| field.name == *name)
                && !class
                    .header
                    .schema
                    .methods
                    .iter()
                    .any(|method| method.name == *name)
        })
        .collect()
}

pub fn narrowing_warnings(
    path: &Path,
    source: &str,
    class: &ParsedClass,
    types: &[&str],
) -> Vec<Diagnostic> {
    let mut warnings = Vec::new();
    for function in &class.functions {
        let body = &source[function.body.clone()];
        let params = function
            .params
            .iter()
            .map(|p| ParamSpec {
                name: p.name.clone(),
                source_location: None,
            })
            .collect::<Vec<_>>();
        if let Ok(lowered) = prepass::transform(path, body, source, function.body.start) {
            let visible = visible_narrow_types(class, source, function.header.start, types);
            let (_, offsets) = crate::body::spike::narrowing_edits(&lowered, &params, &visible);
            for offset in offsets {
                warnings.push(
                    Diagnostic::error(
                        "MINT0331",
                        path,
                        source,
                        Span::new(
                            source,
                            function.body.start + offset,
                            function.body.start + offset + 1,
                        ),
                        "narrowing skipped because the branch assigns to the tested variable",
                        "use a separate local for the value or avoid assigning the tested variable",
                    )
                    .warning(),
                );
            }
        }
    }
    warnings
}

/// Names of the fields `_init` assigns, as bare names or through `self.`.
pub fn assigned_in_init(
    path: &Path,
    source: &str,
    class: &ParsedClass,
) -> std::collections::BTreeSet<String> {
    use full_moon::{
        ast::{Assignment, Var},
        visitors::Visitor,
    };
    #[derive(Default)]
    struct Assigned(std::collections::BTreeSet<String>);
    impl Visitor for Assigned {
        fn visit_assignment(&mut self, assignment: &Assignment) {
            for var in assignment.variables().iter() {
                match var {
                    Var::Name(name) => {
                        self.0.insert(name.token().to_string());
                    }
                    Var::Expression(expr) => {
                        let text = expr
                            .to_string()
                            .chars()
                            .filter(|c| !c.is_whitespace())
                            .collect::<String>();
                        if let Some(name) = text.strip_prefix("self.")
                            && crate::config::valid_identifier(name)
                        {
                            self.0.insert(name.to_owned());
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    let mut assigned = Assigned::default();
    if let Some(init) = class.functions.iter().find(|f| f.name == "_init") {
        let body = &source[init.body.clone()];
        if let Ok(lowered) = prepass::transform(path, body, source, init.body.start)
            && let Ok(ast) =
                full_moon::parse(&format!("local function __init()\n{}\nend", lowered.text))
        {
            assigned.visit_ast(&ast);
        }
    }
    assigned.0
}
pub fn initialization_warnings(path: &Path, source: &str, class: &ParsedClass) -> Vec<Diagnostic> {
    let assigned = assigned_in_init(path, source, class);
    let mut warnings: Vec<Diagnostic> = class
        .fields
        .iter()
        .zip(&class.header.schema.fields)
        .filter(|(decl, field)| {
            let ty = field.type_name.as_deref().unwrap_or("any").trim();
            !decl.synthetic
                && !field.is_static
                && !field.ready
                && decl.initializer.is_none()
                && !assigned.contains(&field.name)
                && !ty.ends_with('?')
                && ty != "any"
                && ty != "unknown"
                && ty != "nil"
                && !ty.split('|').any(|part| part.trim() == "nil")
        })
        .map(|(decl, field)| {
            Diagnostic::error(
                "MINT0410",
                path,
                source,
                Span::new(source, decl.range.start, decl.range.end),
                format!(
                    "field '{}' has no default or assignment in _init",
                    field.name
                ),
                "assign it in _init, provide a default, or make its type optional",
            )
            .warning()
        })
        .collect();
    for function in class.functions.iter().filter(|f| {
        (!f.handler && f.name == "_init")
            || (f.handler
                && crate::schedule::event_kind(&f.name)
                    == Some(crate::schedule::EventKind::RunService))
    }) {
        let (code, message, fix) = if function.handler {
            (
                "MINT0711",
                "a per-frame handler should not yield",
                "move yielding work to a separate task",
            )
        } else {
            (
                "MINT0420",
                "_init should not yield",
                "move yielding work to _ready",
            )
        };
        let body = &source[function.body.clone()];
        let params = function
            .params
            .iter()
            .map(|p| ParamSpec {
                name: p.name.clone(),
                source_location: None,
            })
            .collect::<Vec<_>>();
        let task_references: std::collections::BTreeSet<usize> =
            if file_locals_before(class, source, function.header.start)
                .iter()
                .any(|name| name == "task")
            {
                Default::default()
            } else {
                prepass::transform(path, body, source, function.body.start)
                    .ok()
                    .and_then(|lowered| {
                        crate::body::free_references(
                            &format!("\n{}", lowered.text),
                            &params,
                            function.line,
                        )
                        .ok()
                        .map(|refs| {
                            refs.into_iter()
                                .filter(|r| r.name == "task")
                                .map(|r| {
                                    lowered
                                        .original_span(
                                            source,
                                            function.body.start,
                                            r.location.line.saturating_sub(function.line).max(1),
                                            r.location.column,
                                        )
                                        .start
                                })
                                .collect()
                        })
                    })
                    .unwrap_or_default()
            };
        if let Ok(tokens) = tokenize(path, body) {
            let tokens: Vec<_> = tokens
                .iter()
                .filter(|t| !t.trivia && !t.text.is_empty())
                .collect();
            for (i, token) in tokens.iter().enumerate() {
                let task_wait = token.text == "task"
                    && task_references.contains(&(function.body.start + token.span.start))
                    && (i == 0 || !matches!(tokens[i - 1].text, "." | ":"))
                    && tokens.get(i + 1).is_some_and(|t| t.text == ".")
                    && tokens.get(i + 2).is_some_and(|t| t.text == "wait")
                    && tokens.get(i + 3).is_some_and(|t| t.text == "(");
                let signal_wait = token.text == ":"
                    && tokens.get(i + 1).is_some_and(|t| t.text == "Wait")
                    && tokens.get(i + 2).is_some_and(|t| t.text == "(");
                if task_wait || signal_wait {
                    warnings.push(
                        Diagnostic::error(
                            code,
                            path,
                            source,
                            Span::new(
                                source,
                                function.body.start + token.span.start,
                                function.body.start + token.span.end,
                            ),
                            message,
                            fix,
                        )
                        .warning(),
                    );
                }
            }
        }
    }
    warnings
}

pub fn compile(
    path: &Path,
    source: &str,
    default_side: Option<Side>,
) -> Result<(String, ParsedClass)> {
    compile_mapped(path, source, default_side).map(|(output, class, _)| (output, class))
}

/// Return generated text and per-output-byte original source offsets for user lines.
pub fn compile_mapped(
    path: &Path,
    source: &str,
    default_side: Option<Side>,
) -> Result<(String, ParsedClass, Vec<usize>)> {
    compile_project(path, source, default_side, None, false, &[], &[], &[], None)
}

pub struct Import<'a> {
    pub name: &'a str,
    pub require: &'a str,
    /// True when `require` names a facade because the class itself lives on the
    /// opposite side. A facade exports stubs, not a class, so no type alias is
    /// emitted for it.
    pub facade: bool,
    /// True when that facade is a `<Class>Replica.luau`. It differs from a
    /// remotes facade in one way that matters to the analyzer: it exports
    /// `{Class}Replica`, so the *name* still has to exist as a type alias in this
    /// module, pointing at the replica type rather than at the class.
    pub replica: bool,
}

pub struct Parent<'a> {
    pub class: &'a ParsedClass,
    /// A complete target-specific Luau require expression, supplied by the builder.
    pub require: &'a str,
}

/// Public reactive fields of an imported System used for statically visible writes.
pub struct ReactiveSystem<'a> {
    pub name: &'a str,
    pub fields: Vec<String>,
    pub enum_fields: Vec<(String, String)>,
    pub replicated: Option<&'a crate::replication::ReplicatedClass>,
}

/// Insert line-preserving marks for statically resolved System writes.
fn system_replication_inserts(
    body: &str,
    root: &str,
    replicated: &crate::replication::ReplicatedClass,
    path: &Path,
    source: &str,
    mapping: &[usize],
    fallback: usize,
) -> Result<Vec<crate::body::reactive::Insertion>> {
    let names = replicated
        .fields
        .iter()
        .map(|field| field.name.clone())
        .collect::<Vec<_>>();
    let writes = crate::body::replication::collect_for_root(body, &names, root);
    let mut inserts = vec![];
    for (unique, write) in writes.into_iter().enumerate() {
        if write.multiple {
            let at = mapping.get(write.start).copied().unwrap_or(fallback);
            return Err(err(
                path,
                source,
                Span::new(source, at, at + 1),
                "MINT1207",
                "multiple assignment to a replicated field is unsupported",
                "split it into separate assignments",
            ));
        }
        let bit = replicated
            .fields
            .iter()
            .find(|field| field.name == write.field)
            .invariant("a replicated write names a field of the replication manifest")
            .index;
        let mark = format!("({root} :: any).__mint_repmark({root}, {bit})");
        if write.form == crate::body::replication::WriteForm::Direct {
            let mut old = format!("__mint_repold{unique}");
            while body.contains(&old) {
                old.push('_');
            }
            inserts.push(crate::body::reactive::Insertion {
                offset: write.start,
                text: format!("do local {old} = {root}.{}; ", write.field),
                replace_end: None,
            });
            inserts.push(crate::body::reactive::Insertion {
                offset: write.end,
                text: format!("; if {root}.{} ~= {old} then {mark} end end", write.field),
                replace_end: None,
            });
        } else {
            inserts.push(crate::body::reactive::Insertion {
                offset: write.start,
                text: format!("do {mark} end; "),
                replace_end: None,
            });
        }
    }
    Ok(inserts)
}

fn sort_instrumentation(inserts: &mut [crate::body::reactive::Insertion]) {
    fn priority(text: &str) -> u8 {
        if text.starts_with("do local __mint_repold") {
            1
        } else if text.starts_with("; if ") && text.contains("__mint_repmark") {
            0
        } else if text.starts_with("; if ") {
            1
        } else {
            0
        }
    }
    inserts.sort_by(|a, b| {
        a.offset
            .cmp(&b.offset)
            .then_with(|| b.replace_end.is_some().cmp(&a.replace_end.is_some()))
            .then_with(|| priority(&a.text).cmp(&priority(&b.text)))
    });
}

pub struct Runtime<'a> {
    pub object_require: &'a str,
    pub plugins: &'a crate::plugins::PluginSet,
    pub pool_require: Option<&'a str>,
    pub pooled_descendants: bool,
    pub maid_require: Option<&'a str>,
    pub signal_require: Option<&'a str>,
    pub scheduler_require: Option<&'a str>,
    pub schedule_require: Option<&'a str>,
    pub mint_require: Option<&'a str>,
    pub strict_tags: Option<&'a [String]>,
    pub tag_classes: &'a [(&'a str, bool)],
    pub enums: &'a [(String, Vec<String>)],
    pub builtins: &'a [Import<'a>],
    pub components: &'a [ComponentImport<'a>],
    pub interfaces: &'a [Import<'a>],
    pub narrow_types: &'a [&'a str],
    pub parent_has_interfaces: bool,
    pub resolved_schema: Option<&'a crate::schema::ClassSchema>,
    pub component_members: &'a [&'a ParsedClass],
    pub own_component_members: &'a [&'a ParsedClass],
    pub parent_component_scheduler: bool,
    pub reactive_systems: &'a [ReactiveSystem<'a>],
    pub read_modifier: bool,
    pub debug: bool,
    /// `require` for the replication runtime, present only for classes that
    /// replicate. Its absence is what makes replication cost nothing elsewhere.
    pub replication_require: Option<&'a str>,
    pub binding_require: Option<&'a str>,
    /// The replicated fields of this class, inherited first, in mask order.
    /// `None` means the class does not replicate.
    pub replicated: Option<&'a crate::replication::ReplicatedClass>,
}

#[allow(
    clippy::too_many_arguments,
    reason = "project emission context is passed explicitly"
)]
pub fn compile_project(
    path: &Path,
    source: &str,
    default_side: Option<Side>,
    parent: Option<Parent<'_>>,
    used_as_parent: bool,
    imports: &[Import<'_>],
    inferred_services: &[&str],
    packages: &[Import<'_>],
    runtime: Option<Runtime<'_>>,
) -> Result<(String, ParsedClass, Vec<usize>)> {
    let mut class = if let Some(runtime) = &runtime {
        crate::skeleton::parse_class_with_plugins(path, source, default_side, runtime.plugins)?
    } else {
        parse_class(path, source, default_side)?
    };
    if let Some(runtime) = &runtime {
        runtime.plugins.apply_fields(path, source, &mut class)?;
    }
    if let Some(resolved) = runtime.as_ref().and_then(|runtime| runtime.resolved_schema)
        && !resolved.owned_fields.is_empty()
    {
        for field in &mut class.header.schema.fields {
            if let Some(other) = resolved
                .fields
                .iter()
                .find(|other| other.name == field.name)
            {
                field.type_name = other.type_name.clone();
            }
        }
        for owned in &resolved.owned_fields {
            for name in &owned.delegates {
                if let Some(method) = resolved.methods.iter().find(|method| method.name == *name) {
                    class.header.schema.methods.push(method.clone());
                }
            }
        }
    }
    if class.header.schema.is_component() {
        let Some(runtime) = &runtime else {
            return Err(err(
                path,
                source,
                Span::new(source, 0, 0),
                "MINT0101",
                "component compilation needs a project runtime",
                "build the component in a Mint project",
            ));
        };
        let mut component_imports = imports
            .iter()
            .map(|item| Import {
                name: item.name,
                require: item.require,
                facade: item.facade,
                replica: item.replica,
            })
            .collect::<Vec<_>>();
        component_imports.extend(runtime.builtins.iter().map(|item| Import {
            name: item.name,
            require: item.require,
            facade: item.facade,
            replica: item.replica,
        }));
        let (output, offsets) = component::emit_basic_with_types(
            path,
            source,
            &class,
            &component_imports,
            runtime.components,
            inferred_services,
            packages,
            runtime.signal_require,
            runtime.enums,
            runtime.debug,
            runtime.narrow_types,
        )?;
        return Ok((output, class, offsets));
    }
    // Systems have singleton, not instance, lifecycle semantics.
    if !class.header.schema.components.is_empty()
        && (class.header.schema.is_system() || runtime.is_none())
    {
        return Err(err(
            path,
            source,
            Span::new(source, 0, 0),
            "MINT0101",
            "Component code generation is not yet available",
            "wait for Component lowering",
        ));
    }
    if class.header.schema.is_system()
        && let Some(runtime) = &runtime
    {
        let mut system_imports = imports
            .iter()
            .map(|import| Import {
                name: import.name,
                require: import.require,
                facade: import.facade,
                replica: import.replica,
            })
            .collect::<Vec<_>>();
        system_imports.extend(runtime.builtins.iter().map(|import| Import {
            name: import.name,
            require: import.require,
            facade: true,
            replica: false,
        }));
        if let Some(require) = runtime.mint_require {
            system_imports.push(Import {
                name: "Mint",
                require,
                facade: true,
                replica: false,
            });
        }
        let (output, offsets) = system::emit_basic_with_types(
            path,
            source,
            &class,
            &system_imports,
            inferred_services,
            packages,
            runtime.signal_require,
            runtime.maid_require,
            runtime.reactive_systems,
            runtime.enums,
            runtime.debug,
            runtime.replicated.zip(runtime.replication_require),
            runtime.narrow_types,
        )?;
        return Ok((output, class, offsets));
    }
    let schema = &class.header.schema;
    let parent_dynamic_tags = parent
        .as_ref()
        .is_some_and(|parent| parent.class.header.schema.dynamic_tags);
    let dynamic_tags = schema.dynamic_tags || parent_dynamic_tags;
    let parent_tracked_tags = parent
        .as_ref()
        .is_some_and(|parent| !parent.class.header.schema.tracked_tags.is_empty());
    let tracked_tags = !schema.tracked_tags.is_empty() || parent_tracked_tags;
    if matches!(schema.class_name.as_deref(), Some("Object" | "Mint")) {
        return Err(err(
            path,
            source,
            Span::new(source, 0, 0),
            "MINT0101",
            "'Object' and 'Mint' are reserved runtime names",
            "rename this class",
        ));
    }

    let name = &schema.name;
    let exported_type = schema.class_name.as_deref().unwrap_or(name);
    let alias = schema.class_name.as_deref().filter(|alias| *alias != name);
    if !crate::config::valid_identifier(name) {
        return Err(err(
            path,
            source,
            Span::new(source, 0, 0),
            "MINT0101",
            "file name is not a valid class identifier",
            "rename the file to a valid identifier",
        ));
    }
    if (schema.parent != "Object" && parent.is_none())
        || (class.header.pooled
            && runtime
                .as_ref()
                .and_then(|runtime| runtime.pool_require)
                .is_none())
        || (!schema.tags.is_empty() && runtime.is_none())
        || (schema.dynamic_tags && runtime.is_none())
        || (tracked_tags
            && runtime
                .as_ref()
                .and_then(|runtime| runtime.mint_require)
                .is_none())
    {
        return Err(err(
            path,
            source,
            Span::new(source, 0, 0),
            "MINT0101",
            "this build requires a resolved parent and runtime dependencies",
            "remove the unsupported feature until its milestone is implemented",
        ));
    }
    if !schema.signals.is_empty()
        && runtime
            .as_ref()
            .and_then(|runtime| runtime.signal_require)
            .is_none()
    {
        return Err(err(
            path,
            source,
            Span::new(source, 0, 0),
            "MINT0101",
            "signals require the Signal runtime",
            "compile as part of a project",
        ));
    }
    let event_data: serde_json::Value =
        serde_json::from_str(include_str!("../../../data/events.json")).invariant("event data");
    for (signal, range) in schema.signals.iter().zip(&class.signal_ranges) {
        let span = range
            .as_ref()
            .map(|range| Span::new(source, range.start, range.end))
            .unwrap_or_else(|| Span::line(source, signal.line));
        if event_data["events"]
            .as_array()
            .is_some_and(|events| events.iter().any(|event| event["name"] == signal.name))
        {
            return Err(err(
                path,
                source,
                span,
                "MINT0712",
                format!("signal '{}' conflicts with an event name", signal.name),
                "rename the signal",
            ));
        }
        if signal.name.starts_with("__")
            || matches!(
                signal.name.as_str(),
                "new" | "is" | "cast" | "Destroy" | "HasTag" | "AddTag" | "RemoveTag" | "maid"
            )
            || signal.params.iter().any(|p| p.default.is_some())
        {
            return Err(err(
                path,
                source,
                span,
                "MINT0101",
                "invalid signal name or default parameter",
                "rename the signal or remove parameter defaults",
            ));
        }
        if let Some(parent) = &parent
            && (parent
                .class
                .header
                .schema
                .fields
                .iter()
                .any(|f| f.name == signal.name)
                || parent
                    .class
                    .header
                    .schema
                    .methods
                    .iter()
                    .any(|m| m.name == signal.name)
                || parent
                    .class
                    .header
                    .schema
                    .signals
                    .iter()
                    .any(|s| s.name == signal.name))
        {
            return Err(err(
                path,
                source,
                span,
                "MINT0210",
                format!(
                    "signal '{}' conflicts with an inherited member",
                    signal.name
                ),
                "rename the signal",
            ));
        }
    }
    if let Some(parent) = &parent {
        for field in &class.fields {
            if parent
                .class
                .header
                .schema
                .signals
                .iter()
                .any(|signal| signal.name == field.name)
            {
                return Err(err(
                    path,
                    source,
                    Span::new(source, field.range.start, field.range.end),
                    "MINT0210",
                    format!("field '{}' conflicts with an inherited signal", field.name),
                    "rename the field",
                ));
            }
        }
        for function in class.functions.iter().filter(|function| !function.handler) {
            if parent
                .class
                .header
                .schema
                .signals
                .iter()
                .any(|signal| signal.name == function.name)
            {
                return Err(err(
                    path,
                    source,
                    Span::new(source, function.header.start, function.header.end),
                    "MINT0210",
                    format!(
                        "function '{}' conflicts with an inherited signal",
                        function.name
                    ),
                    "rename the function",
                ));
            }
        }
    }
    for handler in &schema.ons {
        let kind = crate::schedule::event_kind(&handler.target);
        let signal = schema
            .signals
            .iter()
            .find(|signal| signal.name == handler.target)
            .or_else(|| {
                parent.as_ref().and_then(|p| {
                    p.class
                        .header
                        .schema
                        .signals
                        .iter()
                        .find(|signal| signal.name == handler.target)
                })
            });
        if kind.is_none() && signal.is_none() && !handler.target.contains('.') {
            return Err(err(
                path,
                source,
                Span::line(source, handler.line),
                "MINT0101",
                format!("unknown on target '{}'", handler.target),
                "use an own signal, scheduled event or dotted event target",
            ));
        }
        if kind.is_none()
            && (handler.order.priority.is_some()
                || !handler.order.before.is_empty()
                || !handler.order.after.is_empty())
        {
            return Err(err(
                path,
                source,
                Span::line(source, handler.line),
                "MINT0101",
                "ordering clauses are only valid for scheduled events or startup phases",
                "remove ordering clauses",
            ));
        }
        let count = if kind.is_some() {
            Some(crate::schedule::event_parameter_types(&handler.target).len())
        } else {
            signal.map(|signal| signal.params.len())
        };
        if handler.params.iter().any(|param| param.default.is_some())
            || count.is_some_and(|count| handler.params.len() > count)
        {
            return Err(err(
                path,
                source,
                Span::line(source, handler.line),
                "MINT0101",
                "invalid event handler parameters",
                "remove defaults and do not exceed the event parameter count",
            ));
        }
        let runtime_ready = if kind == Some(crate::schedule::EventKind::RunService) {
            runtime
                .as_ref()
                .and_then(|runtime| runtime.scheduler_require)
                .is_some()
        } else if kind == Some(crate::schedule::EventKind::Phase) {
            runtime
                .as_ref()
                .and_then(|runtime| runtime.mint_require)
                .is_some()
        } else {
            runtime
                .as_ref()
                .and_then(|runtime| runtime.maid_require)
                .is_some()
        };
        if !runtime_ready {
            return Err(err(
                path,
                source,
                Span::line(source, handler.line),
                "MINT0101",
                "event handler requires a project runtime",
                "compile as part of a project",
            ));
        }
    }
    for hook in class
        .functions
        .iter()
        .filter(|f| matches!(f.name.as_str(), "_init" | "_ready" | "_destroy"))
    {
        if !matches!(hook.kind, MethodKind::Public | MethodKind::Override)
            || (hook.name != "_init" && !hook.params.is_empty())
        {
            return Err(err(
                path,
                source,
                Span::new(source, hook.header.start, hook.header.end),
                "MINT0101",
                format!("invalid lifecycle hook '{}'", hook.name),
                "use an instance func; _ready and _destroy take no parameters",
            ));
        }
    }
    if parent.is_none()
        && class
            .functions
            .iter()
            .any(|f| matches!(f.kind, MethodKind::Override))
    {
        return Err(err(
            path,
            source,
            Span::new(source, 0, 0),
            "MINT0211",
            "override has no resolved parent method",
            "remove override or extend a class with this method",
        ));
    }
    let mut function_errors = Diagnostics::default();
    for (field, metadata) in class
        .fields
        .iter()
        .zip(&schema.fields)
        .filter(|(_, f)| f.ready)
    {
        if metadata.is_static || field.initializer.is_none() {
            function_errors.extend(err(
                path,
                source,
                Span::new(source, field.range.start, field.range.end),
                "MINT0101",
                "@ready requires an instance field with an initializer",
                "remove static and provide an initial value",
            ));
        }
    }
    let ready_names = schema
        .fields
        .iter()
        .filter(|f| f.ready)
        .map(|f| f.name.clone())
        .chain(parent.as_ref().into_iter().flat_map(|p| {
            p.class
                .header
                .schema
                .fields
                .iter()
                .filter(|f| f.ready && !f.private)
                .map(|f| f.name.clone())
        }))
        .collect::<Vec<_>>();
    if let Some(init) = class.functions.iter().find(|f| f.name == "_init") {
        let body = &source[init.body.clone()];
        let lowered = prepass::transform(path, body, source, init.body.start)?;
        let params = init
            .params
            .iter()
            .map(|p| ParamSpec {
                name: p.name.clone(),
                source_location: None,
            })
            .collect::<Vec<_>>();
        if let Ok(refs) =
            crate::body::free_references(&format!("\n{}", lowered.text), &params, init.line)
        {
            for reference in refs {
                if ready_names.contains(&reference.name) {
                    let span = lowered.original_span(
                        source,
                        init.body.start,
                        reference.location.line.saturating_sub(init.line).max(1),
                        reference.location.column,
                    );
                    function_errors.extend(err(
                        path,
                        source,
                        span,
                        "MINT0501",
                        format!("@ready field '{}' cannot be used in _init", reference.name),
                        "access it in _ready or later",
                    ));
                }
            }
        }
        let tokens = tokenize(path, body)?;
        let tokens = tokens
            .iter()
            .filter(|token| !token.trivia && !token.text.is_empty())
            .collect::<Vec<_>>();
        for triple in tokens.windows(3) {
            if triple[0].text == "self"
                && triple[1].text == "."
                && ready_names.iter().any(|name| name == triple[2].text)
            {
                function_errors.extend(err(
                    path,
                    source,
                    Span::new(
                        source,
                        init.body.start + triple[2].span.start,
                        init.body.start + triple[2].span.end,
                    ),
                    "MINT0501",
                    format!("@ready field '{}' cannot be used in _init", triple[2].text),
                    "access it in _ready or later",
                ));
            }
        }
    }
    if runtime.is_none()
        && (schema.uses_maid
            || schema.fields.iter().any(|f| f.ready)
            || class
                .functions
                .iter()
                .any(|f| matches!(f.name.as_str(), "_ready" | "_destroy")))
    {
        function_errors.extend(err(
            path,
            source,
            Span::new(source, 0, 0),
            "MINT9001",
            "lifecycle hooks require a project runtime",
            "build the containing project with mint build",
        ));
    }
    for field in schema.fields.iter().filter(|field| field.reactive) {
        let signal_name = reactive_signal_name(&field.name);
        let ty = schema
            .signals
            .iter()
            .find(|signal| signal.name == signal_name)
            .and_then(|signal| signal.params.first())
            .and_then(|param| param.type_name.as_deref());
        if !ty.is_some_and(|ty| {
            matches!(
                ty.trim(),
                "number" | "string" | "boolean" | "Vector2" | "Vector3"
            ) || runtime
                .as_ref()
                .is_some_and(|runtime| runtime.enums.iter().any(|(name, _)| name == ty.trim()))
        }) {
            function_errors.extend(err(
                path,
                source,
                Span::line(source, field.line),
                "MINT0721",
                format!("reactive field '{}' has an unsupported type", field.name),
                "use number, string, boolean, Vector2, Vector3, or a supported enum",
            ));
        }
    }
    for field in class.fields.iter().filter(|field| {
        !field.synthetic
            && matches!(
                field.name.as_str(),
                "new"
                    | "is"
                    | "cast"
                    | "Destroy"
                    | "HasTag"
                    | "AddTag"
                    | "RemoveTag"
                    | "maid"
                    | "__fields"
                    | "__ownedFields"
                    | "__implements"
                    | "__methods"
                    | "__parent"
                    | "__index"
                    | "__pool"
                    | "__mintGeneration"
                    | "__mintReadyThread"
                    | "__mintPluginDestroying"
                    | "__plugin_init"
                    | "__plugin_ready"
                    | "__plugin_destroy"
            )
    }) {
        function_errors.extend(err(
            path,
            source,
            Span::new(source, field.range.start, field.range.end),
            "MINT0101",
            format!("'{}' is reserved for generated class machinery", field.name),
            "rename this field",
        ));
    }
    let mut project_classes: Vec<&str> = imports.iter().map(|import| import.name).collect();
    project_classes.push(name);
    let project_enums = runtime.as_ref().map_or(&[][..], |rt| rt.enums);
    let local_type_aliases = file_type_aliases(&class, source);
    let mut types = Vec::new();
    for (field, decl) in schema.fields.iter().zip(&class.fields) {
        let ty = field
            .type_name
            .clone()
            .or_else(|| field.inferred_type.clone())
            .or_else(|| {
                decl.initializer.as_deref().and_then(|value| {
                    infer_type_with_enums(
                        value,
                        &project_classes,
                        &local_type_aliases,
                        project_enums,
                    )
                })
            });
        let ty = ty.or_else(|| {
            schema
                .owned_fields
                .iter()
                .any(|owned| owned.name == field.name && owned.delegates.is_empty())
                .then(|| "any".to_owned())
        });
        let ty = match ty {
            Some(ty) => ty,
            None => {
                function_errors.extend(err(
                    path,
                    source,
                    Span::new(source, decl.range.start, decl.range.end),
                    "MINT0401",
                    format!("cannot infer type of '{}'", field.name),
                    "write an explicit type annotation",
                ));
                "any".to_owned()
            }
        };
        types.push(ty);
    }
    let mut edits: Vec<Edit> = class
        .annotation_ranges
        .iter()
        .map(|range| erase_range_edit(source, range.clone()))
        .collect();
    let header_tokens = tokenize(path, source)?;
    let mut services = class.header.services.clone();
    for service in inferred_services {
        if !services.iter().any(|name| name == service) {
            services.push((*service).to_owned());
        }
    }
    let package_names = class.header.packages.clone();
    let package_requires: std::collections::BTreeMap<&str, &str> = packages
        .iter()
        .map(|import| (import.name, import.require))
        .collect();
    // A real build resolves every declared package before emission, so a
    // missing require is a compiler bug. The analysis path (the LSP's inlay
    // hints and source maps, most tests) passes no package imports at all:
    // it has no require to emit, so it emits nothing for the declaration
    // there instead of crashing the session.
    let package_requires_required = runtime.is_some();
    let service_line_local = |line: usize| -> String {
        class
            .header
            .services
            .iter()
            .zip(&class.header.service_spans)
            .filter(|(_, span)| span.line == line)
            .map(|(name, _)| format!("local {name} = game:GetService(\"{name}\");"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let package_line_local = |line: usize| -> String {
        class
            .header
            .packages
            .iter()
            .zip(&class.header.package_spans)
            .filter(|(_, span)| span.line == line)
            .filter_map(|(name, _)| {
                let require = package_requires.get(name.as_str()).copied();
                match require {
                    Some(require) => Some(format!("local {name} = {require};")),
                    None if package_requires_required => {
                        None.invariant("every declared package has a resolved require")
                    }
                    None => None,
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    };

    let header_lines = header_tokens
        .iter()
        .filter(|t| !t.trivia && !t.text.is_empty() && t.span.start < class.header.member_offset)
        .map(|t| t.span.line)
        .collect::<std::collections::BTreeSet<_>>();
    let mut offset = 0;
    for (index, line) in source.split_inclusive('\n').enumerate() {
        let end = offset + line.trim_end_matches('\n').len();
        if header_lines.contains(&(index + 1)) {
            // The names declared on this line are emitted on this line, one
            // `local` per name, so the block form stays line-preserving and an
            // error points at the right name. A line that declares nothing
            // (including the block's braces) is blanked like any other header.
            let line_number = index + 1;
            let text = [
                service_line_local(line_number),
                package_line_local(line_number),
            ]
            .into_iter()
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
            edits.push(Edit {
                start: offset,
                end,
                text,
                mapping: None,
            });
        }
        offset += line.len();
    }
    let mut signal_type_strings = Vec::with_capacity(schema.signals.len());
    for (sig_idx, signal) in schema.signals.iter().enumerate() {
        let range = class.signal_ranges.get(sig_idx).and_then(|r| r.as_ref());
        let pspans = class
            .signal_param_spans
            .get(sig_idx)
            .map(|v| v.as_slice())
            .unwrap_or(&[]);
        let (edit, types_str) = signal_edit_and_types(
            source,
            sig_idx,
            &signal.name,
            &signal.params,
            range,
            pspans,
            false,
        );
        if let Some(edit) = edit {
            edits.push(edit);
        }
        signal_type_strings.push(types_str);
    }
    let mut field_names = schema
        .fields
        .iter()
        .filter(|f| !f.is_static)
        .map(|f| f.name.clone())
        .collect::<Vec<_>>();
    if let Some(parent) = &parent {
        field_names.extend(
            parent
                .class
                .header
                .schema
                .fields
                .iter()
                .filter(|f| !f.private && !f.is_static)
                .map(|f| f.name.clone()),
        );
    }
    field_names.extend(schema.signals.iter().map(|signal| signal.name.clone()));
    if let Some(parent) = &parent {
        field_names.extend(
            parent
                .class
                .header
                .schema
                .signals
                .iter()
                .map(|signal| signal.name.clone()),
        );
    }
    if let Some(runtime) = &runtime {
        for component in runtime.component_members {
            let schema = &component.header.schema;
            field_names.extend(
                schema
                    .fields
                    .iter()
                    .filter(|field| !field.private && !field.is_static)
                    .map(|field| field.name.clone()),
            );
            field_names.extend(schema.signals.iter().map(|signal| signal.name.clone()));
        }
    }
    // Plain file-level helpers are not rewritten. Reject captures of class
    // members rather than producing an unresolved or accidentally global name.
    if runtime
        .as_ref()
        .is_some_and(|runtime| runtime.maid_require.is_some())
    {
        field_names.push("maid".into());
    }
    let mut method_names = schema
        .methods
        .iter()
        .map(|m| m.name.clone())
        .collect::<Vec<_>>();
    if let Some(parent) = &parent {
        method_names.extend(
            parent
                .class
                .header
                .schema
                .methods
                .iter()
                .filter(|m| !matches!(m.kind, MethodKind::Private))
                .map(|m| m.name.clone()),
        );
    }
    if let Some(runtime) = &runtime {
        for component in runtime.component_members {
            method_names.extend(
                component
                    .header
                    .schema
                    .methods
                    .iter()
                    .filter(|method| {
                        matches!(method.kind, MethodKind::Public | MethodKind::Override)
                            && !matches!(method.name.as_str(), "_init" | "_ready" | "_destroy")
                    })
                    .map(|method| method.name.clone()),
            );
        }
    }
    for range in &class.passthrough {
        let declaration = &source[range.clone()];
        let tokens = tokenize(path, declaration)?;
        let words: Vec<_> = tokens
            .iter()
            .filter(|t| !t.trivia && !t.text.is_empty())
            .collect();
        if words.first().is_some_and(|t| t.text == "local")
            && words.get(1).is_some_and(|t| t.text == "function")
        {
            let first_line = Span::new(source, range.start, range.end).line;
            let body = if first_line == 1 {
                declaration.to_owned()
            } else {
                format!("\n{declaration}")
            };
            if let Err(errors) = resolve_body_with_methods(
                &body,
                &field_names,
                &method_names,
                &[],
                first_line.saturating_sub(1),
            ) {
                function_errors.extend(Diagnostics(
                    errors
                        .into_iter()
                        .map(|d| {
                            Diagnostic::error(
                                "MINT0310",
                                path,
                                source,
                                Span::at_line_column(source, d.location.line, d.location.column),
                                d.message,
                                "move the helper into a private func or pass values explicitly",
                            )
                        })
                        .collect(),
                ));
            }
        }
    }
    let uses_mint_name = runtime
        .as_ref()
        .and_then(|runtime| runtime.mint_require)
        .is_some()
        && tokenize(path, source)?
            .iter()
            .any(|token| !token.trivia && token.text == "Mint");
    let uses_object_name = runtime.is_some()
        && tokenize(path, source)?
            .iter()
            .any(|token| !token.trivia && token.text == "Object");
    let mut file_locals = file_locals(&class, source);
    if uses_object_name {
        file_locals.push("Object".into());
    }
    if uses_mint_name {
        file_locals.push("Mint".into());
    }
    file_locals.extend(imports.iter().map(|import| import.name.to_owned()));
    if let Some(runtime) = &runtime {
        file_locals.extend(runtime.builtins.iter().map(|import| import.name.to_owned()));
    }
    file_locals.extend(services.iter().cloned());
    file_locals.extend(package_names.iter().cloned());
    let mut public_methods = schema
        .methods
        .iter()
        .filter(|m| matches!(m.kind, MethodKind::Public | MethodKind::Override))
        .map(|m| m.name.clone())
        .collect::<Vec<_>>();
    if let Some(runtime) = &runtime {
        for component in runtime.component_members {
            public_methods.extend(
                component
                    .header
                    .schema
                    .methods
                    .iter()
                    .filter(|method| {
                        matches!(method.kind, MethodKind::Public | MethodKind::Override)
                            && !matches!(method.name.as_str(), "_init" | "_ready" | "_destroy")
                    })
                    .map(|method| method.name.clone()),
            );
        }
    }
    if runtime.is_some() {
        public_methods.push("HasTag".into());
        if dynamic_tags {
            public_methods.extend(["AddTag".into(), "RemoveTag".into()]);
        }
    }
    let private_methods = schema
        .methods
        .iter()
        .filter(|m| matches!(m.kind, MethodKind::Private))
        .map(|m| m.name.clone())
        .collect::<Vec<_>>();
    for method in class
        .functions
        .iter()
        .filter(|f| matches!(f.kind, MethodKind::Private) && file_locals.contains(&f.name))
    {
        function_errors.extend(err(
            path,
            source,
            Span::new(source, method.header.start, method.header.end),
            "MINT0311",
            format!(
                "private function '{}' conflicts with a file-local binding",
                method.name
            ),
            "rename the private function or file-local binding",
        ));
    }
    let mut static_methods = schema
        .methods
        .iter()
        .filter(|m| matches!(m.kind, MethodKind::Static))
        .map(|m| m.name.clone())
        .collect::<Vec<_>>();
    if let Some(parent) = &parent {
        public_methods.extend(
            parent
                .class
                .header
                .schema
                .methods
                .iter()
                .filter(|m| matches!(m.kind, MethodKind::Public | MethodKind::Override))
                .map(|m| m.name.clone()),
        );
        static_methods.extend(
            parent
                .class
                .header
                .schema
                .methods
                .iter()
                .filter(|m| matches!(m.kind, MethodKind::Static))
                .map(|m| m.name.clone()),
        );
    }
    let static_fields = schema
        .fields
        .iter()
        .filter(|f| f.is_static)
        .map(|f| f.name.clone())
        .collect::<Vec<_>>();
    let replicating = runtime
        .as_ref()
        .is_some_and(|runtime| runtime.replicated.is_some());
    let globals = known_globals_for(replicating);
    let static_context = ResolveContext {
        fields: &field_names,
        methods: &public_methods,
        private_methods: &private_methods,
        static_fields: &static_fields,
        static_methods: &static_methods,
        reserved_bindings: &[],
        file_locals: &file_locals,
        known_globals: &globals,
        class_name: name,
        parent_name: if parent.is_some() {
            "__mint_parent"
        } else {
            &schema.parent
        },
        static_context: true,
        check_unknown: true,
    };
    for ((field, metadata), ty) in class.fields.iter().zip(&schema.fields).zip(&mut types) {
        if field.synthetic {
            continue;
        }
        let mut scoped_locals = file_locals_before(&class, source, field.range.start);
        scoped_locals.extend(imports.iter().map(|import| import.name.to_owned()));
        if let Some(runtime) = &runtime {
            scoped_locals.extend(runtime.builtins.iter().map(|import| import.name.to_owned()));
        }
        scoped_locals.extend(services.iter().cloned());
        scoped_locals.extend(packages.iter().map(|import| import.name.to_owned()));
        if uses_object_name {
            scoped_locals.push("Object".into());
        }
        if uses_mint_name {
            scoped_locals.push("Mint".into());
        }
        if let Some(alias) = alias {
            scoped_locals.push(alias.to_owned());
        }
        let field_context = ResolveContext {
            file_locals: &scoped_locals,
            ..static_context
        };
        if !source[field.range.clone()].contains('\n') {
            let text = if metadata.ready && field.initializer.is_some() {
                let value = field
                    .initializer
                    .as_deref()
                    .invariant("ready initializer validated");
                let range = &source[field.range.clone()];
                let base = field.range.start + range.rfind(value).unwrap_or(0);
                let context = ResolveContext {
                    static_context: false,
                    ..field_context
                };
                let resolved =
                    match resolve_expression(path, source, base, metadata.line, value, &context) {
                        Ok(r) => r,
                        Err(e) => {
                            function_errors.extend(e);
                            "nil".to_owned()
                        }
                    };
                format!(
                    "local function __ready_{}(self: {name}Internal) return {resolved} end",
                    field.name
                )
            } else if metadata.is_static {
                let expression = if let Some(value) = field.initializer.as_deref() {
                    let range = &source[field.range.clone()];
                    let base = field.range.start + range.rfind(value).unwrap_or(0);
                    match resolve_expression(
                        path,
                        source,
                        base,
                        metadata.line,
                        value,
                        &field_context,
                    ) {
                        Ok(r) => r,
                        Err(e) => {
                            function_errors.extend(e);
                            "nil".to_owned()
                        }
                    }
                } else {
                    "nil".to_owned()
                };
                format!("{name}.{} = {expression}", field.name)
            } else {
                field
                    .initializer
                    .as_deref()
                    .filter(|expr| !inline_default(expr))
                    .map(|expr| {
                        if class.header.pooled {
                            format!(
                                "local function __def_{}(): {} return {} end",
                                field.name, ty, expr
                            )
                        } else {
                            format!("local function __def_{}() return {} end", field.name, expr)
                        }
                    })
                    .unwrap_or_default()
            };
            edits.push(Edit {
                start: field.range.start,
                end: field.range.end,
                text,
                mapping: None,
            });
        } else {
            let mut b = EditBuilder::new(field.range.start);
            let mut has_type_alias = false;
            if let Some(tr) = &field.type_range {
                let alias = format!("__mint_fty_{}", field.name);
                b.advance_newlines(source, tr.start);
                b.push_gen(tr.start, &format!("type {alias} = "));
                b.push_verbatim(source, tr.clone());
                b.push_gen(tr.end, "; ");
                *ty = alias;
                has_type_alias = true;
            }
            if metadata.ready {
                if let Some(ir) = field.init_range.clone() {
                    let init_line = Span::new(source, ir.start, ir.start).line;
                    let context = ResolveContext {
                        static_context: false,
                        ..field_context
                    };
                    let resolved = match resolve_expression(
                        path,
                        source,
                        ir.start,
                        init_line,
                        &source[ir.clone()],
                        &context,
                    ) {
                        Ok(r) => r,
                        Err(e) => {
                            function_errors.extend(e);
                            "nil".to_owned()
                        }
                    };
                    let ret_annot = if has_type_alias {
                        format!(": {ty}")
                    } else {
                        String::new()
                    };
                    b.advance_newlines(source, ir.start);
                    b.push_gen(
                        ir.start,
                        &format!(
                            "local function __ready_{}(self: {name}Internal){ret_annot} return ",
                            field.name
                        ),
                    );
                    b.push_resolved(source, ir.clone(), &resolved);
                    b.push_gen(ir.end, " end");
                }
            } else if metadata.is_static {
                if let Some(ir) = field.init_range.clone() {
                    let init_line = Span::new(source, ir.start, ir.start).line;
                    let resolved = match resolve_expression(
                        path,
                        source,
                        ir.start,
                        init_line,
                        &source[ir.clone()],
                        &field_context,
                    ) {
                        Ok(r) => r,
                        Err(e) => {
                            function_errors.extend(e);
                            "nil".to_owned()
                        }
                    };
                    b.advance_newlines(source, ir.start);
                    if has_type_alias {
                        let vname = format!("___sdef_{}", field.name);
                        b.push_gen(ir.start, &format!("local {vname}: {ty} = "));
                        b.push_resolved(source, ir.clone(), &resolved);
                        b.push_gen(ir.end, &format!("; {name}.{} = {vname}", field.name));
                    } else {
                        b.push_gen(ir.start, &format!("{name}.{} = ", field.name));
                        b.push_resolved(source, ir, &resolved);
                    }
                } else {
                    b.advance_newlines(source, field.range.end);
                    b.push_gen(field.range.end, &format!("{name}.{} = nil", field.name));
                }
            } else if let Some(ir) = field.init_range.clone() {
                let ret_annot = if has_type_alias || class.header.pooled {
                    format!(": {ty}")
                } else {
                    String::new()
                };
                b.advance_newlines(source, ir.start);
                b.push_gen(
                    ir.start,
                    &format!("local function __def_{}(){ret_annot} return ", field.name),
                );
                b.push_verbatim(source, ir.clone());
                b.push_gen(ir.end, " end");
            }
            edits.push(b.finish(source, field.range.end));
        }
    }
    let mut reactive_fields: Vec<String> = schema
        .fields
        .iter()
        .filter(|field| field.reactive)
        .map(|field| field.name.clone())
        .chain(parent.as_ref().into_iter().flat_map(|p| {
            p.class
                .header
                .schema
                .fields
                .iter()
                .filter(|field| field.reactive && !field.private)
                .map(|field| field.name.clone())
        }))
        .collect();
    if let Some(runtime) = &runtime {
        for component in runtime.component_members {
            reactive_fields.extend(
                component
                    .header
                    .schema
                    .fields
                    .iter()
                    .filter(|field| field.reactive && !field.private)
                    .map(|field| field.name.clone()),
            );
        }
    }
    let mut handler_connections: Vec<String> = Vec::new();
    let mut scheduled_handlers: Vec<(String, String)> = Vec::new();
    let mut phase_handlers: Vec<(String, String)> = Vec::new();
    let mut fn_epilogues: std::collections::BTreeMap<String, MultilineFnEpilogue> =
        std::collections::BTreeMap::new();
    let mut epilogue_checks = String::new();
    // Each function is compiled by itself: an error in one says nothing
    // about the next, so all of them are reported (Round 7.1 M3). Nothing is
    // generated when any field or function failed.
    for (function_index, f) in class.functions.iter().enumerate() {
        let outcome: Result<()> = (|| {
            if matches!(
                f.name.as_str(),
                "new"
                    | "is"
                    | "cast"
                    | "Destroy"
                    | "HasTag"
                    | "AddTag"
                    | "RemoveTag"
                    | "maid"
                    | "__fields"
                    | "__ownedFields"
                    | "__implements"
                    | "__methods"
                    | "__parent"
                    | "__index"
                    | "__pool"
                    | "__mintGeneration"
                    | "__mintReadyThread"
                    | "__mintPluginDestroying"
                    | "__plugin_init"
                    | "__plugin_ready"
                    | "__plugin_destroy"
            ) {
                return Err(err(
                    path,
                    source,
                    Span::new(source, f.header.start, f.header.end),
                    "MINT0101",
                    format!("'{}' is reserved for generated class machinery", f.name),
                    "rename this func",
                ));
            }
            let body = &source[f.body.clone()];
            let body_tokens = tokenize(path, body).map_err(|mut errors| {
                for diagnostic in &mut errors.0 {
                    diagnostic.span = Span::new(
                        source,
                        f.body.start + diagnostic.span.start,
                        f.body.start + diagnostic.span.end,
                    );
                }
                errors
            })?;
            if parent.is_none()
                && runtime.is_none()
                && body_tokens
                    .iter()
                    .any(|token| !token.trivia && token.text == "super")
            {
                return Err(err(
                    path,
                    source,
                    Span::new(source, f.body.start, f.body.end),
                    "MINT0314",
                    "super requires the Object runtime",
                    "compile as part of a project",
                ));
            }
            let signature_tokens = tokenize(path, &source[f.header.clone()])?;
            let mut specs = Vec::new();
            for p in &f.params {
                let position = signature_tokens
                    .iter()
                    .find(|t| !t.trivia && t.text == p.name)
                    .map(|t| {
                        Span::new(
                            source,
                            f.header.start + t.span.start,
                            f.header.start + t.span.end,
                        )
                    });
                specs.push(ParamSpec {
                    name: p.name.clone(),
                    source_location: position.map(|at| SourceLocation {
                        line: at.line,
                        column: at.column,
                    }),
                });
            }
            let preliminary = prepass::transform(path, body, source, f.body.start)?;
            let mut lowered = if let Some(runtime) = &runtime {
                let mut shadowed = file_locals_before(&class, source, f.header.start);
                if let Ok(bound) =
                    crate::body::bound_names(&format!("\n{}", preliminary.text), &specs, f.line)
                {
                    shadowed.extend(bound);
                }
                let enums = runtime
                    .enums
                    .iter()
                    .filter(|(name, _)| !shadowed.contains(name))
                    .cloned()
                    .collect::<Vec<_>>();
                prepass::transform_with_enums(
                    path,
                    body,
                    source,
                    f.body.start,
                    &enums,
                    runtime.debug,
                )?
            } else {
                preliminary
            };
            let mut narrow_types = vec![name.as_str()];
            if let Some(runtime) = &runtime {
                narrow_types.extend(runtime.narrow_types.iter().copied());
            }
            let narrow_types = visible_narrow_types(&class, source, f.header.start, &narrow_types);
            let (narrowing, _) =
                crate::body::spike::narrowing_edits(&lowered, &specs, &narrow_types);
            lowered.append_edits(narrowing);
            let wrapped_body = format!("\n{}", lowered.text);
            if !dynamic_tags
                && let Ok(calls) = crate::body::self_method_calls(&wrapped_body, &specs, f.line)
            {
                for call in calls {
                    if matches!(call.name.as_str(), "AddTag" | "RemoveTag")
                        && (call.receiver == "self" || !file_locals.contains(&call.name))
                    {
                        return Err(err(
                            path,
                            source,
                            lowered.original_span(
                                source,
                                f.body.start,
                                call.location.line.saturating_sub(f.line).max(1),
                                call.location.column,
                            ),
                            "MINT0730",
                            format!("{} requires dynamic tags", call.name),
                            "declare dynamic tags in the class header",
                        ));
                    }
                }
            }
            if let Some(allowed) = runtime.as_ref().and_then(|runtime| runtime.strict_tags)
                && let Ok(calls) = crate::body::tag_calls(&wrapped_body, &specs, f.line)
            {
                let user_locals = file_locals_before(&class, source, f.header.start);
                for call in calls {
                    let is_tag_api = (call.receiver == "self"
                        && matches!(call.name.as_str(), "HasTag" | "AddTag" | "RemoveTag"))
                        || (call.receiver == "Mint"
                            && call.name == "getTagged"
                            && !user_locals.contains(&call.receiver))
                        || (call.receiver == call.name
                            && matches!(call.name.as_str(), "HasTag" | "AddTag" | "RemoveTag")
                            && !user_locals.contains(&call.name));
                    if is_tag_api && !allowed.contains(&call.tag) {
                        return Err(err(
                            path,
                            source,
                            lowered.original_span(
                                source,
                                f.body.start,
                                call.location.line.saturating_sub(f.line).max(1),
                                call.location.column,
                            ),
                            "MINT0731",
                            format!("tag '{}' is not declared in mint.config", call.tag),
                            "add it to the tags list or disable tagsStrict",
                        ));
                    }
                }
            }
            if let Some(runtime) = &runtime
                && let Ok(calls) =
                    crate::body::parameter_method_calls(&wrapped_body, &specs, f.line)
            {
                for call in calls {
                    let class = f
                        .params
                        .iter()
                        .find(|param| param.name == call.receiver)
                        .and_then(|param| param.type_name.as_deref())
                        .and_then(|ty| {
                            runtime
                                .tag_classes
                                .iter()
                                .find(|(name, _)| *name == ty.trim())
                        });
                    if let Some((_, has_dynamic_tags)) = class {
                        let span = lowered.original_span(
                            source,
                            f.body.start,
                            call.location.line.saturating_sub(f.line).max(1),
                            call.location.column,
                        );
                        if !has_dynamic_tags && matches!(call.name.as_str(), "AddTag" | "RemoveTag")
                        {
                            return Err(err(
                                path,
                                source,
                                span,
                                "MINT0730",
                                format!(
                                    "{} requires dynamic tags on the receiver class",
                                    call.name
                                ),
                                "declare dynamic tags in the receiver class",
                            ));
                        }
                        if let (Some(allowed), Some(tag)) = (runtime.strict_tags, call.tag)
                            && !allowed.contains(&tag)
                        {
                            return Err(err(
                                path,
                                source,
                                span,
                                "MINT0731",
                                format!("tag '{tag}' is not declared in mint.config"),
                                "add it to the tags list or disable tagsStrict",
                            ));
                        }
                    }
                }
            }
            let mut scoped_locals = file_locals_before(&class, source, f.header.start);
            scoped_locals.extend(imports.iter().map(|import| import.name.to_owned()));
            if let Some(runtime) = &runtime {
                scoped_locals.extend(runtime.builtins.iter().map(|import| import.name.to_owned()));
            }
            scoped_locals.extend(services.iter().cloned());
            scoped_locals.extend(packages.iter().map(|import| import.name.to_owned()));
            if uses_object_name {
                scoped_locals.push("Object".into());
            }
            if uses_mint_name {
                scoped_locals.push("Mint".into());
            }
            if let Some(alias) = alias {
                scoped_locals.push(alias.to_owned());
            }
            let context = ResolveContext {
                fields: &field_names,
                methods: &public_methods,
                private_methods: &private_methods,
                static_fields: &static_fields,
                static_methods: &static_methods,
                reserved_bindings: &[],
                file_locals: &scoped_locals,
                known_globals: &globals,
                class_name: name,
                parent_name: if parent.is_some() {
                    "__mint_parent"
                } else if runtime.is_some() {
                    "__mint_Object"
                } else {
                    &schema.parent
                },
                static_context: matches!(f.kind, MethodKind::Static)
                    || (f.handler
                        && crate::schedule::event_kind(&f.name)
                            == Some(crate::schedule::EventKind::Phase)),
                check_unknown: true,
            };
            let mut effective_params = f.params.clone();
            let handler_name = if f.handler {
                let signal = schema
                    .signals
                    .iter()
                    .find(|signal| signal.name == f.name)
                    .or_else(|| {
                        parent.as_ref().and_then(|p| {
                            p.class
                                .header
                                .schema
                                .signals
                                .iter()
                                .find(|signal| signal.name == f.name)
                        })
                    });
                if let Some(signal) = signal {
                    for (param, original) in effective_params.iter_mut().zip(&signal.params) {
                        if param.type_name.is_none() {
                            param.type_name = original.type_name.clone();
                        }
                    }
                }
                let event_kind = crate::schedule::event_kind(&f.name);
                let scheduled = event_kind == Some(crate::schedule::EventKind::RunService);
                let phase = event_kind == Some(crate::schedule::EventKind::Phase);
                if scheduled {
                    for (param, ty) in effective_params
                        .iter_mut()
                        .zip(crate::schedule::event_parameter_types(&f.name))
                    {
                        if param.type_name.is_none() {
                            param.type_name = Some(ty);
                        }
                    }
                }
                let suffix = f
                    .name
                    .chars()
                    .map(|c| {
                        if c.is_ascii_alphanumeric() || c == '_' {
                            c
                        } else {
                            '_'
                        }
                    })
                    .collect::<String>();
                let method = format!(
                    "__on_{}_{}",
                    suffix,
                    handler_connections.len() + scheduled_handlers.len() + phase_handlers.len()
                );
                if scheduled {
                    scheduled_handlers.push((f.name.clone(), method.clone()));
                } else if phase {
                    phase_handlers.push((f.name.clone(), method.clone()));
                } else {
                    let target = if signal.is_some() {
                        format!("self.{}", f.name)
                    } else {
                        let base =
                            f.header.start + source[f.header.clone()].find(&f.name).unwrap_or(0);
                        let target_line = Span::new(source, base, base).line;
                        resolve_expression(path, source, base, target_line, &f.name, &context)?
                    };
                    let reactive = reactive_fields
                        .iter()
                        .find(|field| reactive_signal_name(field) == f.name);
                    let callback = if let Some(field) = reactive {
                        format!(
                            "(self :: any).__reactive_{field} = true; local __ok, __error = pcall({name}.{method}, self, ...); (self :: any).__reactive_{field} = nil; if not __ok then error(__error, 0) end"
                        )
                    } else {
                        format!("{name}.{method}(self, ...)")
                    };
                    handler_connections.push(format!("self.maid:Connect(({target} :: any), function(...) if not __mint_Object.is(self) or rawget(self :: any, \"__destroyed\") or rawget(self :: any, \"__destroying\")__MINT_GENERATION_GUARD__ then return end; {callback} end)"));
                }
                Some(method)
            } else {
                None
            };
            let (rewritten,resolver_edits) = resolve_body_with_context_edits(&wrapped_body,&context,&specs,f.line).map_err(|errors|Diagnostics(errors.into_iter().map(|d|{
            let fix=match d.code {"MINT0301"=>"Mint's parser (full-moon 3.0.0) does not support this syntax. Move this code into a plain .luau module and call it.","MINT0320"=>"declare the name, import it, or correct its spelling","MINT0312"=>"wrap the method in an explicit closure", "MINT0313"=>"use instance members in an instance function", "MINT0314"=>"use super.Method(...) with a dot",_=>"rename the binding or use a Mint method"};
            Diagnostic::error(d.code,path,source,if d.location.line <= f.line { Span::at_line_column(source,d.location.line,d.location.column) } else { lowered.original_span(source,f.body.start,d.location.line - f.line,d.location.column) },d.message,fix)
        }).collect()))?;
            let prefix = format!(
                "{}local function __mint_body({}) ",
                "\n".repeat(f.line.saturating_sub(1)),
                f.params
                    .iter()
                    .map(|p| p.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            let rewritten_body = rewritten
                .strip_prefix(&prefix)
                .and_then(|s| s.strip_suffix("\nend\n"))
                .and_then(|s| s.strip_prefix('\n'))
                .invariant("resolver preserves wrapper");
            let mut body_map: Vec<usize> = (0..lowered.text.len())
                .map(|offset| f.body.start + lowered.original_offset(offset))
                .collect();
            for edit in resolver_edits.iter().rev() {
                let start = edit
                    .start
                    .checked_sub(1)
                    .invariant("body resolver does not edit its wrapper");
                let end = edit
                    .end
                    .checked_sub(1)
                    .invariant("body resolver does not edit its wrapper");
                let mapped = f.body.start + lowered.original_offset(start);
                body_map.splice(
                    start..end,
                    std::iter::repeat_n(mapped, edit.replacement.len()),
                );
            }
            assert_eq!(body_map.len(), rewritten_body.len());
            if schema.annotation_args.contains_key("bind") {
                let writes = crate::body::replication::collect(rewritten_body, &["target".into()]);
                if let Some(write) = writes.first() {
                    let mapped = body_map.get(write.start).copied().unwrap_or(f.body.start);
                    return Err(err(
                        path,
                        source,
                        Span::new(source, mapped, mapped + 1),
                        "MINT1501",
                        "the binding target and its replica are read-only",
                        "do not assign to target or mutate replica fields",
                    ));
                }
                if crate::component::has_unsafe_replication_alias(
                    rewritten_body,
                    "target",
                    Some("number"),
                ) {
                    return Err(err(
                        path,
                        source,
                        Span::new(source, f.body.start, f.body.start + 1),
                        "MINT1501",
                        "binding self cannot escape while target is protected",
                        "avoid passing or storing self outside member access",
                    ));
                }
                if crate::component::has_escaped_binding_target(rewritten_body) {
                    return Err(err(
                        path,
                        source,
                        Span::new(source, f.body.start, f.body.start + 1),
                        "MINT1501",
                        "binding target cannot escape through an alias or call",
                        "read replica fields directly rather than storing or passing target",
                    ));
                }
                if crate::component::has_dynamic_self_write(rewritten_body) {
                    return Err(err(
                        path,
                        source,
                        Span::new(source, f.body.start, f.body.start + 1),
                        "MINT1501",
                        "a computed self write may replace the protected binding target",
                        "use a named field instead of a computed self write",
                    ));
                }
            }
            let enum_reactive_fields = reactive_fields
                .iter()
                .filter_map(|field| {
                    let ty = schema
                        .signals
                        .iter()
                        .chain(
                            parent
                                .as_ref()
                                .into_iter()
                                .flat_map(|parent| parent.class.header.schema.signals.iter()),
                        )
                        .chain(
                            runtime
                                .as_ref()
                                .into_iter()
                                .flat_map(|runtime| runtime.component_members.iter())
                                .flat_map(|component| component.header.schema.signals.iter()),
                        )
                        .find(|signal| signal.name == reactive_signal_name(field))?
                        .params
                        .first()?
                        .type_name
                        .as_ref()?;
                    runtime.as_ref().filter(|runtime| {
                        runtime.enums.iter().any(|(name, _)| name == ty.trim())
                    })?;
                    Some((field.clone(), ty.clone()))
                })
                .collect::<Vec<_>>();
            let inserts = crate::body::reactive::instrument(
                rewritten_body,
                &reactive_fields,
                &enum_reactive_fields,
                runtime.as_ref().is_some_and(|runtime| runtime.debug),
            )
            .map_err(|(offset, dynamic)| {
                let mapped = body_map.get(offset).copied().unwrap_or(f.body.start);
                if dynamic {
                    err(
                        path,
                        source,
                        Span::new(source, mapped, mapped + 1),
                        "MINT0722",
                        "dynamic assignment to self may bypass reactive notifications",
                        "use a named field assignment",
                    )
                } else {
                    err(
                        path,
                        source,
                        Span::new(source, mapped, mapped + 1),
                        "MINT0720",
                        "multiple assignment to a reactive field is unsupported",
                        "split it into separate assignments",
                    )
                }
            })?;
            // Replicated writes: a scalar compares old against new and marks dirty
            // only when the value changed; a table or an in-place write marks
            // unconditionally, because the whole value is sent either way and
            // comparing a table would cost more than sending it (3.2.5).
            let mut inserts = inserts;
            if let Some(runtime) = &runtime {
                let source_locals = file_locals_before(&class, source, f.header.start);
                for system in runtime.reactive_systems {
                    if f.params
                        .iter()
                        .any(|parameter| parameter.name == system.name)
                        || source_locals.iter().any(|local| local == system.name)
                        || field_names
                            .iter()
                            .chain(&public_methods)
                            .chain(&private_methods)
                            .chain(&static_fields)
                            .chain(&static_methods)
                            .any(|member| member == system.name)
                    {
                        continue;
                    }
                    let system_inserts = crate::body::reactive::instrument_for_root(
                        rewritten_body,
                        &system.fields,
                        &system.enum_fields,
                        runtime.debug,
                        system.name,
                    )
                    .map_err(|(offset, dynamic)| {
                        let mapped = body_map.get(offset).copied().unwrap_or(f.body.start);
                        err(
                            path,
                            source,
                            Span::new(source, mapped, mapped + 1),
                            if dynamic { "MINT0722" } else { "MINT0720" },
                            "unsupported reactive System assignment",
                            "use separate named field assignments",
                        )
                    })?;
                    inserts.extend(system_inserts);
                    if let Some(replicated) = system.replicated {
                        inserts.extend(system_replication_inserts(
                            rewritten_body,
                            system.name,
                            replicated,
                            path,
                            source,
                            &body_map,
                            f.body.start,
                        )?);
                    }
                }
            }
            if let Some(replicated) = runtime.as_ref().and_then(|runtime| runtime.replicated) {
                let names: Vec<String> = replicated
                    .fields
                    .iter()
                    .map(|field| field.name.clone())
                    .collect();
                // `replicate(f)` is the escape hatch for writes the compiler cannot
                // see. It is recognized here, where the field list is known, so a
                // misuse is a diagnostic rather than a call to a name that happens
                // to exist (3.2.11).
                let (marks, misuse) =
                    crate::body::replication::explicit_marks(rewritten_body, &names);
                if let Some(offset) = misuse {
                    let mapped = body_map.get(offset).copied().unwrap_or(f.body.start);
                    return Err(err(
                        path,
                        source,
                        Span::new(source, mapped, mapped + 1),
                        "MINT1208",
                        "`replicate(...)` takes one replicated field of this class",
                        "write `replicate(loot)` with a field declared `@replicated` in this class",
                    ));
                }
                for (field, start, end) in marks {
                    let Some(known) = replicated.fields.iter().find(|f| f.name == field) else {
                        continue;
                    };
                    // Replace the intrinsic with the mark it stands for. The ranges
                    // come from the same rewritten body, so an insertion at `start`
                    // and `end` keeps every later line number intact.
                    // Replace the whole call. The span is exact, so the statement
                    // becomes the mark with no wrapper and no stray `end`.
                    inserts.push(crate::body::reactive::Insertion {
                        offset: start,
                        text: format!("do __rmark(self, {}) end", known.index),
                        // The replaced range is consumed, which no other insertion
                        // does; `end` carries it so the loop can skip the original.
                        replace_end: Some(end),
                    });
                }
                let writes = crate::body::replication::collect(rewritten_body, &names);
                if let Some(write) = writes.iter().find(|write| write.multiple) {
                    let mapped = body_map.get(write.start).copied().unwrap_or(f.body.start);
                    return Err(err(
                        path,
                        source,
                        Span::new(source, mapped, mapped + 1),
                        "MINT1207",
                        "multiple assignment to a replicated field is unsupported",
                        "split it into separate assignments so the client can be told which field changed",
                    ));
                }
                let mut unique = 0usize;
                for write in writes {
                    let Some(field) = replicated
                        .fields
                        .iter()
                        .find(|field| field.name == write.field)
                    else {
                        continue;
                    };
                    let bit = field.index;
                    if write.form == crate::body::replication::WriteForm::Direct {
                        // `do local __rold = self.f; <stmt>; if self.f ~= __rold
                        // then __rmark(self, bit) end end` — the same shape the
                        // reactive insertion uses, so both stay line-preserving.
                        unique += 1;
                        let old = format!("__rold{unique}");
                        inserts.push(crate::body::reactive::Insertion {
                            offset: write.start,
                            text: format!("do local {} = self.{}; ", old, write.field),
                            replace_end: None,
                        });
                        inserts.push(crate::body::reactive::Insertion {
                            offset: write.end,
                            text: format!(
                                "; if self.{field} ~= {old} then __rmark(self, {bit}) end end",
                                field = write.field
                            ),
                            replace_end: None,
                        });
                    } else {
                        // In-place writes and mutating calls cannot be compared by
                        // value: the field is still the same table.
                        inserts.push(crate::body::reactive::Insertion {
                            offset: write.start,
                            text: format!("do __rmark(self, {bit}) end; "),
                            replace_end: None,
                        });
                    }
                }
            }
            // Insertions come from two passes (reactive and replication), so the
            // order is not guaranteed. Sorting by offset — with a replacement ahead
            // of anything else at the same offset — is what makes the reverse walk
            // below keep earlier offsets valid.
            sort_instrumentation(&mut inserts);
            let mut body_text = rewritten_body.to_owned();
            for insert in inserts.iter().rev() {
                let mapped = body_map.get(insert.offset).copied().unwrap_or(f.body.end);
                match insert.replace_end {
                    Some(end) => {
                        body_text.replace_range(insert.offset..end, &insert.text);
                        body_map.splice(
                            insert.offset..end,
                            std::iter::repeat_n(mapped, insert.text.len()),
                        );
                    }
                    None => {
                        body_text.insert_str(insert.offset, &insert.text);
                        body_map.splice(
                            insert.offset..insert.offset,
                            std::iter::repeat_n(mapped, insert.text.len()),
                        );
                    }
                }
            }
            edits.push(Edit {
                start: f.body.start,
                end: f.body.end,
                text: body_text,
                mapping: Some(body_map),
            });
            let destroy_tail = if runtime.is_some() && !f.handler && f.name == "_destroy" {
                format!(
                    " if rawget(self :: any, \"__destroying\") and (getmetatable(self :: any) :: any)._destroy ~= {name}._destroy then rawset(self :: any, \"__parentDestroyCalled\", true) end;"
                )
            } else {
                String::new()
            };
            if !source[f.header.clone()].contains('\n') {
                let params = signature_decl(&effective_params);
                let comma = if params.is_empty() { "" } else { ", " };
                let ret = f
                    .returns
                    .as_ref()
                    .map(|s| format!(": {s}"))
                    .unwrap_or_default();
                let mut defaults = String::new();
                let mut search_offset = 0;
                for (i, p) in f.params.iter().enumerate() {
                    if let Some(value) = &p.default {
                        let (raw_val, base, def_line) = if let Some(dr) =
                            f.param_spans.get(i).and_then(|ps| ps.default_range.clone())
                        {
                            (
                                &source[dr.clone()],
                                dr.start,
                                Span::new(source, dr.start, dr.start).line,
                            )
                        } else {
                            let header = &source[f.header.clone()];
                            let found = header[search_offset..]
                                .find(value)
                                .map(|n| n + search_offset)
                                .unwrap_or(0);
                            search_offset = found + value.len();
                            (value.as_str(), f.header.start + found, f.line)
                        };
                        let resolved =
                            resolve_expression(path, source, base, def_line, raw_val, &context)?;
                        let arg = argument_name(&f.params, i);
                        let ty = p.type_name.as_deref().unwrap_or("any");
                        defaults.push_str(&format!(
                        " if {arg} == nil then {arg} = {resolved} end; local {}: {ty} = {arg} :: {ty}",
                        p.name
                    ));
                    }
                }
                let mut signature = if let Some(method) = handler_name {
                    if crate::schedule::event_kind(&f.name)
                        == Some(crate::schedule::EventKind::Phase)
                    {
                        format!("function {name}.{method}({params}){ret}{defaults}")
                    } else {
                        format!(
                            "function {name}.{method}(self: {name}Internal{comma}{params}){ret}{defaults}"
                        )
                    }
                } else {
                    match f.kind {
                        MethodKind::Private => format!(
                            "function {}(self: {name}Internal{comma}{params}){ret}{defaults}",
                            f.name
                        ),
                        MethodKind::Static => {
                            format!("function {name}.{}({params}){ret}{defaults}", f.name)
                        }
                        MethodKind::Public | MethodKind::Override => format!(
                            "function {name}.{}(self: {name}Internal{comma}{params}){ret}{defaults}",
                            f.name
                        ),
                    }
                };
                signature.push_str(&destroy_tail);
                edits.push(Edit {
                    start: f.header.start,
                    end: f.header.end,
                    text: signature,
                    mapping: None,
                });
            } else {
                let internal_ty = format!("{name}Internal");
                let (fn_target, takes_self) = if let Some(method) = handler_name {
                    let is_phase = crate::schedule::event_kind(&f.name)
                        == Some(crate::schedule::EventKind::Phase);
                    (format!("{name}.{method}"), !is_phase)
                } else {
                    match f.kind {
                        MethodKind::Private => (f.name.clone(), true),
                        MethodKind::Static => (format!("{name}.{}", f.name), false),
                        MethodKind::Public | MethodKind::Override => {
                            (format!("{name}.{}", f.name), true)
                        }
                    }
                };
                let (edit, fn_epi) = build_multiline_fn_header(
                    source,
                    function_index,
                    f,
                    &effective_params,
                    &fn_target,
                    takes_self.then_some(internal_ty.as_str()),
                    &destroy_tail,
                    |raw, base, def_line| {
                        resolve_expression(path, source, base, def_line, raw, &context)
                    },
                )?;
                edits.push(edit);
                if !f.handler {
                    if let Some(chk) = &fn_epi.epilogue_check {
                        epilogue_checks.push_str(chk);
                    }
                    fn_epilogues.insert(f.name.clone(), fn_epi);
                }
            }
            Ok(())
        })();
        if let Err(errors) = outcome {
            function_errors.extend(errors);
        }
    }
    if !function_errors.0.is_empty() {
        return Err(function_errors);
    }
    edits.sort_by_key(|e| e.start);
    if edits.windows(2).any(|w| w[0].end > w[1].start) {
        return Err(err(
            path,
            source,
            Span::new(source, 0, 0),
            "MINT0101",
            "overlapping compiler edits",
            "report this compiler bug",
        ));
    }
    let mut out = source.to_owned();
    let mut mapping: Vec<usize> = (0..source.len()).collect();
    for e in edits.iter().rev() {
        if source[e.start..e.end]
            .bytes()
            .filter(|x| *x == b'\n')
            .count()
            != e.text.bytes().filter(|x| *x == b'\n').count()
        {
            return Err(err(
                path,
                source,
                Span::new(source, e.start, e.end),
                "MINT0101",
                "compiler edit changed source line count",
                "report this compiler bug",
            ));
        }
        out.replace_range(e.start..e.end, &e.text);
        let replacement = e
            .mapping
            .clone()
            .unwrap_or_else(|| vec![e.start; e.text.len()]);
        mapping.splice(e.start..e.end, replacement);
    }
    let mut insert = 0;
    for line in out.split_inclusive('\n') {
        if line.trim_start().starts_with("--!") {
            insert += line.len()
        } else {
            break;
        }
    }
    // A lone unterminated directive must remain a complete first line; otherwise
    // the generated prologue becomes part of its comment.
    if insert == out.len() && insert > 0 && !out.ends_with('\n') {
        out.push('\n');
        mapping.push(source.len());
        insert += 1;
    }
    let forwards = private_methods
        .iter()
        .map(|method| format!("local {method} = nil :: any; "))
        .collect::<String>();
    if parent.is_some() && file_locals.iter().any(|n| n == "__mint_parent") {
        return Err(err(
            path,
            source,
            Span::new(source, 0, 0),
            "MINT0311",
            "file-local binding conflicts with generated parent alias",
            "rename __mint_parent",
        ));
    }
    let parent_prologue = parent
        .as_ref()
        .map(|parent| {
            format!(
                "local __mint_parent = {}; type __MintParent = __mint_parent.{}; ",
                parent.require, parent.class.header.schema.name
            )
        })
        .unwrap_or_default();
    let parent_copy = if parent.is_some() {
        format!(
            "{name}.__parent = __mint_parent; for __k, __v in pairs((__mint_parent :: any).__methods) do {name}[__k] = __v end; "
        )
    } else {
        String::new()
    };
    let pool_prologue = runtime
        .as_ref()
        .and_then(|runtime| runtime.pool_require)
        .map(|require| format!("local __mint_Pool = {require}; "))
        .unwrap_or_default();
    let builtin_prologue = runtime
        .as_ref()
        .map(|runtime| {
            runtime
                .builtins
                .iter()
                .map(|import| format!("local {} = {}; ", import.name, import.require))
                .collect::<String>()
        })
        .unwrap_or_default();
    let import_prologue = imports
        .iter()
        .map(|import| {
            // A facade has no class type to alias: it exports stubs, not a
            // class, and `Shop` used as a type from the opposite side is
            // MINT1011 rather than an alias to nothing.
            let alias = if import.replica {
                // `Enemy?` in client code must mean "a replica". Luau does not
                // re-export the facade's own `export type Enemy`, so the alias has
                // to be spelled against the required module.
                format!(
                    "type {} = {}.{}Replica; ",
                    import.name, import.name, import.name
                )
            } else if import.facade || local_type_aliases.iter().any(|name| name == import.name) {
                String::new()
            } else {
                format!("type {} = {}.{}; ", import.name, import.name, import.name)
            };
            format!("local {} = {}; {alias}", import.name, import.require)
        })
        .collect::<String>();
    let service_prologue = services
        .iter()
        .filter(|service| !class.header.services.contains(service))
        .map(|service| format!("local {service} = game:GetService(\"{service}\"); "))
        .collect::<String>();
    let schedule_prologue = runtime
        .as_ref()
        .and_then(|runtime| runtime.schedule_require)
        .map(|require| format!("local __mint_Schedule = {require}; "))
        .unwrap_or_default();
    let scheduler_prologue = runtime.as_ref().and_then(|runtime| runtime.scheduler_require).map(|require| format!("local __mint_Scheduler = {require}; __mint_Scheduler.configure(__mint_Schedule :: any); ")).unwrap_or_default();
    let mint_prologue = runtime
        .as_ref()
        .and_then(|runtime| runtime.mint_require)
        .map(|require| {
            format!(
                "local __mint_Mint = {require}; {}{}",
                if uses_mint_name {
                    "local Mint = __mint_Mint; local _ = Mint; "
                } else {
                    ""
                },
                if runtime
                    .as_ref()
                    .is_some_and(|runtime| runtime.schedule_require.is_some())
                    && !phase_handlers.is_empty()
                {
                    "__mint_Mint.configure(__mint_Schedule :: any); "
                } else {
                    ""
                }
            ) + if runtime
                .as_ref()
                .is_some_and(|runtime| runtime.debug && runtime.scheduler_require.is_some())
            {
                "__mint_Mint.setLeakReporter(__mint_Scheduler.leakReport); "
            } else {
                ""
            }
        })
        .unwrap_or_default();
    let signal_prologue = runtime
        .as_ref()
        .and_then(|runtime| runtime.signal_require)
        .map(|require| format!("local __mint_Signal = {require}; "))
        .unwrap_or_default();
    let maid_prologue = runtime
        .as_ref()
        .and_then(|runtime| runtime.maid_require)
        .map(|require| format!("local __mint_Maid = {require}; "))
        .unwrap_or_default();
    let runtime_prologue = runtime
        .as_ref()
        .map(|runtime| format!("local __mint_Object = {}; {}", runtime.object_require, if uses_object_name { "local Object = __mint_Object; local _ = Object; type Object = __mint_Object.Object; " } else { "" }))
        .unwrap_or_default();
    // Only a replicating class requires the replication runtime, so a project
    // without `@replicated` gains no require and no startup cost.
    let replication_prologue = runtime
        .as_ref()
        .and_then(|runtime| runtime.replication_require)
        .map(|require| format!("local __mint_Rep = {require}; "))
        .unwrap_or_default();
    let binding_prologue = runtime
        .as_ref()
        .and_then(|runtime| runtime.binding_require)
        .map(|require| format!("local __mint_Binding = {require}; "))
        .unwrap_or_default();
    let tags = if !schema.tags.is_empty() {
        let mut code = if parent.is_some() {
            format!("{name}.__tags = table.clone((__mint_parent :: any).__tags or {{}}); ")
        } else {
            format!("{name}.__tags = {{}}; ")
        };
        for tag in &schema.tags {
            code.push_str(&format!("{name}.__tags[\"{tag}\"] = true; "));
        }
        code
    } else if parent.is_some() {
        format!("{name}.__tags = (__mint_parent :: any).__tags; ")
    } else {
        String::new()
    };
    let tracked = if !schema.tracked_tags.is_empty() {
        let mut code = if parent.is_some() {
            format!(
                "{name}.__trackedTags = table.clone((__mint_parent :: any).__trackedTags or {{}}); "
            )
        } else {
            format!("{name}.__trackedTags = {{}}; ")
        };
        for tag in &schema.tracked_tags {
            code.push_str(&format!("{name}.__trackedTags[\"{tag}\"] = true; "));
        }
        code
    } else if parent_tracked_tags {
        format!("{name}.__trackedTags = (__mint_parent :: any).__trackedTags; ")
    } else {
        String::new()
    };
    // The mark function and the class descriptor are emitted once per class.
    // `__rmark` does a rawget and an `or`, then a single table store: it is the
    // whole hot path of a replicated write.
    let replication_class = runtime
        .as_ref()
        .and_then(|runtime| runtime.replicated)
        .map(|replicated| {
            let fields: Vec<String> = replicated
                .fields
                .iter()
                .map(|field| format!("\"{}\"", field.name))
                .collect();
            format!(
                "{name}.__repId = {id}; {name}.__repName = \"{qualified}\"; \
                 __mint_Rep.describe({id}, \"{qualified}\", {{ {fields} }}, {rate}); \
                 local __rmark = __mint_Rep.mark({name}); \
                 {name}.__rregister = __mint_Rep.register; {name}.__runregister = __mint_Rep.unregister; ",
                id = replicated.id,
                qualified = replicated.qualified_name,
                fields = fields.join(", "),
                rate = replicated.rate,
            )
        })
        .unwrap_or_default();
    let dynamic_tag_methods = if dynamic_tags {
        format!(
            "{name}.AddTag = __mint_Object.AddTag; {name}.RemoveTag = __mint_Object.RemoveTag; "
        )
    } else {
        String::new()
    };
    let runtime_class = runtime
        .as_ref()
        .map(|_| format!("{name}.__mint = true; {name}.Destroy = __mint_Object.Destroy; {name}.HasTag = __mint_Object.HasTag; {dynamic_tag_methods}{tags}{tracked}"))
        .unwrap_or_default();
    let component_prologue = runtime
        .as_ref()
        .map(|runtime| {
            runtime
                .components
                .iter()
                .enumerate()
                .map(|(id, component)| {
                    format!("local __mint_component_{id} = {}; ", component.require)
                })
                .collect::<String>()
        })
        .unwrap_or_default();
    let interface_prologue = runtime
        .as_ref()
        .map(|runtime| {
            runtime
                .interfaces
                .iter()
                .enumerate()
                .map(|(id, interface)| {
                    format!("local __mint_interface_{id} = {}; ", interface.require)
                })
                .collect::<String>()
        })
        .unwrap_or_default();
    let alias_prologue = alias
        .map(|alias| format!("local {alias} = {name}; local _ = {alias}; "))
        .unwrap_or_default();
    let prologue = format!(
        "{service_prologue}{pool_prologue}{builtin_prologue}{import_prologue}{component_prologue}{interface_prologue}{parent_prologue}{runtime_prologue}{maid_prologue}{signal_prologue}{replication_prologue}{binding_prologue}{schedule_prologue}{scheduler_prologue}{mint_prologue}local {name} = {{}} :: any; {name}.__index = {name}; {alias_prologue}{parent_copy}{runtime_class}{replication_class}{forwards}"
    );
    let prologue = if out[insert..].starts_with('\n') || out[insert..].starts_with("\r\n") {
        prologue.trim_end()
    } else {
        &prologue
    };
    out.insert_str(insert, prologue);
    mapping.splice(insert..insert, std::iter::repeat_n(insert, prologue.len()));
    if !out.ends_with('\n') {
        out.push('\n');
    }
    let hooks = |phase: &str| -> Result<Vec<String>> {
        if let Some(runtime) = &runtime {
            runtime.plugins.render_hooks(path, source, schema, phase)
        } else {
            Ok(Vec::new())
        }
    };
    let init_hooks = hooks("init")?;
    let ready_hooks = hooks("ready")?;
    let destroy_hooks = hooks("destroy")?;
    let epilogue_hooks = hooks("epilogue")?;
    for (phase, snippets) in [
        ("init", &init_hooks),
        ("ready", &ready_hooks),
        ("destroy", &destroy_hooks),
    ] {
        if !snippets.is_empty() {
            out.push_str(&format!("\nfunction {name}.__plugin_{phase}(self: any)\n"));
            for snippet in snippets {
                out.push_str(&format!("    do\n{snippet}\n    end\n"));
            }
            out.push_str("end\n");
        }
    }
    let unregister = if runtime
        .as_ref()
        .is_some_and(|runtime| runtime.replicated.is_some())
    {
        format!("    if rawget(self, \"__mintReplicated\") then {name}.__runregister(self) end\n")
    } else {
        String::new()
    };
    if class.header.pooled {
        let capacity = class.header.pool_capacity.unwrap_or(0);
        let plugin_destroy = if destroy_hooks.is_empty() {
            String::new()
        } else {
            format!(
                "    if rawget(self, \"__mintPluginDestroying\") then return end\n    rawset(self, \"__mintPluginDestroying\", true)\n    {name}.__plugin_destroy(self)\n    rawset(self, \"__mintPluginDestroying\", nil)\n"
            )
        };
        out.push_str(&format!("\n{name}.__pool = __mint_Pool.new({capacity})\nfunction {name}.Destroy(self: any)\n    if rawget(self, \"__destroyed\") then\n        if {name}.__debug then warn(\"double Destroy on pooled {name}\") end\n        return\n    end\n    local __thread = rawget(self, \"__mintReadyThread\")\n    if type(__thread) == \"thread\" and __thread ~= coroutine.running() and coroutine.status(__thread) == \"suspended\" then task.cancel(__thread) end\n{plugin_destroy}{unregister}    __mint_Object.Destroy(self)\n    if rawget(self, \"__destroyed\") then {name}.__pool:Put(self) end\nend\n"));
    } else if !destroy_hooks.is_empty() {
        out.push_str(&format!("\nfunction {name}.Destroy(self: any)\n    if rawget(self, \"__destroyed\") or rawget(self, \"__destroying\") or rawget(self, \"__mintPluginDestroying\") then return end\n    rawset(self, \"__mintPluginDestroying\", true)\n    {name}.__plugin_destroy(self)\n    rawset(self, \"__mintPluginDestroying\", nil)\n{unregister}    __mint_Object.Destroy(self)\nend\n"));
    } else if runtime
        .as_ref()
        .is_some_and(|runtime| runtime.replicated.is_some())
    {
        // A replicating class must tell the runtime when an object goes away,
        // even when it has no destroy hook of its own: without this, a Destroy
        // would leave a live replica on every client.
        out.push_str(&format!("\nfunction {name}.Destroy(self: any)\n    if rawget(self, \"__destroyed\") then return end\n{unregister}    __mint_Object.Destroy(self)\nend\n"));
    }
    let mut public = properties(
        &schema.fields,
        &types,
        false,
        runtime
            .as_ref()
            .is_some_and(|runtime| runtime.read_modifier),
    );
    if runtime.is_some() && parent.is_none() {
        if !public.is_empty() {
            public.push_str(", ");
        }
        public.push_str(&format!(
            "Destroy: (self: {exported_type}) -> (), HasTag: (self: {exported_type}, tag: string) -> boolean"
        ));
    }
    if dynamic_tags && !parent_dynamic_tags {
        if !public.is_empty() {
            public.push_str(", ");
        }
        public.push_str(&format!("AddTag: (self: {exported_type}, tag: string) -> (), RemoveTag: (self: {exported_type}, tag: string) -> ()"));
    }
    for (sig_idx, signal) in schema.signals.iter().enumerate() {
        if !public.is_empty() {
            public.push_str(", ");
        }
        let types = signal_type_strings
            .get(sig_idx)
            .map(String::as_str)
            .unwrap_or("");
        public.push_str(&format!("{}: __mint_Signal.Signal<{types}>", signal.name));
    }
    for m in schema
        .methods
        .iter()
        .filter(|m| matches!(m.kind, MethodKind::Public | MethodKind::Override))
    {
        if !public.is_empty() {
            public.push_str(", ");
        }
        if let Some(epi) = fn_epilogues.get(&m.name) {
            public.push_str(&epi.format_method(&m.name, Some(exported_type)));
        } else {
            let args = param_decl(&m.params);
            let comma = if args.is_empty() { "" } else { ", " };
            public.push_str(&format!(
                "{}: (self: {exported_type}{comma}{args}) -> {}",
                m.name,
                m.returns.as_deref().unwrap_or("()")
            ));
        }
    }
    let mut private = properties(&schema.fields, &types, true, false);
    if runtime
        .as_ref()
        .is_some_and(|runtime| runtime.read_modifier)
    {
        for (field, ty) in schema
            .fields
            .iter()
            .zip(&types)
            .filter(|(field, _)| field.reactive && !field.private)
        {
            if !private.is_empty() {
                private.push_str(", ");
            }
            private.push_str(&format!("{}: {}", field.name, ty));
        }
    }
    if runtime
        .as_ref()
        .is_some_and(|runtime| runtime.maid_require.is_some())
    {
        if !private.is_empty() {
            private.push_str(", ");
        }
        private.push_str("maid: __mint_Maid.Maid");
    }
    let parent_intersection = if parent.is_some() {
        "__MintParent & "
    } else {
        ""
    };
    let component_intersection = runtime
        .as_ref()
        .map(|runtime| {
            runtime
                .components
                .iter()
                .enumerate()
                .map(|(id, component)| {
                    format!(
                        "__mint_component_{id}.{} & ",
                        component.class.header.schema.name
                    )
                })
                .collect::<String>()
        })
        .unwrap_or_default();
    let interface_intersection = runtime
        .as_ref()
        .map(|runtime| {
            runtime
                .interfaces
                .iter()
                .enumerate()
                .map(|(id, interface)| format!("__mint_interface_{id}.{} & ", interface.name))
                .collect::<String>()
        })
        .unwrap_or_default();
    let file_stem_alias = alias
        .map(|_| format!("export type {name} = {exported_type}\n"))
        .unwrap_or_default();
    out.push_str(&format!("-- [mint] generated\nexport type {exported_type} = {parent_intersection}{component_intersection}{interface_intersection}{{ {public} }}\n{file_stem_alias}type {name}Internal = {exported_type} & {{ {private} }}\n"));
    if runtime.as_ref().is_some_and(|runtime| runtime.debug) {
        out.push_str(&format!("-- [mint:debug]\n{name}.__debug = true\n"));
        // Timer and Input tracing are per-build, not per-class: enable them from
        // the first debug class that imports the helper (S19, S21). Guarded by
        // the import so a project that never uses them emits nothing extra.
        for helper in ["Timer", "Input"] {
            if runtime
                .as_ref()
                .is_some_and(|runtime| runtime.builtins.iter().any(|import| import.name == helper))
            {
                out.push_str(&format!("{helper}.setTrace(true)\n"));
            }
        }
    }
    let own_init = class.functions.iter().find(|f| f.name == "_init");
    let init = own_init.or_else(|| {
        parent
            .as_ref()
            .and_then(|p| p.class.functions.iter().find(|f| f.name == "_init"))
    });
    let params = if own_init.is_some()
        && let Some(epi) = fn_epilogues.get("_init")
    {
        epi.params.as_slice()
    } else {
        init.map(|f| f.params.as_slice()).unwrap_or(&[])
    };
    let binding_target = schema.annotation_args.get("bind").map(|name| name.trim());
    let decl = if let Some(target) = binding_target {
        format!("__mint_target: {target}")
    } else {
        param_decl(params)
    };
    let args = params
        .iter()
        .map(|p| p.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let mut generation_name = "__mint_generation".to_owned();
    while params
        .iter()
        .any(|parameter| parameter.name == generation_name)
    {
        generation_name.push('_');
    }
    let mut ready_thread_name = "__mint_ready_thread".to_owned();
    while params
        .iter()
        .any(|parameter| parameter.name == ready_thread_name)
    {
        ready_thread_name.push('_');
    }
    let field_uses_inline = |f: &crate::skeleton::FieldDecl, expr: &str| {
        (f.synthetic || !source[f.range.clone()].contains('\n')) && inline_default(expr)
    };
    let mut values = class
        .fields
        .iter()
        .zip(&schema.fields)
        .filter(|(_, schema)| !schema.is_static)
        .map(|(f, _)| {
            let expr = if schema
                .fields
                .iter()
                .find(|field| field.name == f.name)
                .is_some_and(|field| field.ready)
            {
                "nil"
            } else {
                f.initializer.as_deref().unwrap_or("nil")
            };
            let value = if field_uses_inline(f, expr) {
                expr.to_owned()
            } else {
                format!("__def_{}()", f.name)
            };
            format!("{} = {}", f.name, value)
        })
        .collect::<Vec<_>>()
        .join(", ");
    for signal in &schema.signals {
        if !values.is_empty() {
            values.push_str(", ");
        }
        values.push_str(&format!("{} = __mint_Signal.new()", signal.name));
    }
    let schedule_identity = schema.class_name.as_deref().unwrap_or(name);
    let has_component_phases = runtime.as_ref().is_some_and(|runtime| {
        runtime.own_component_members.iter().any(|component| {
            component.header.schema.ons.iter().any(|handler| {
                crate::schedule::event_kind(&handler.target)
                    == Some(crate::schedule::EventKind::Phase)
            })
        })
    });
    if !has_component_phases {
        for (phase, method) in &phase_handlers {
            out.push_str(&format!(
                "__mint_Mint.registerPhase(\"{phase}\", \"{schedule_identity}\", {name}.{method})\n"
            ));
        }
    }
    let has_component_schedule = runtime.as_ref().is_some_and(|runtime| {
        runtime.own_component_members.iter().any(|component| {
            component.header.schema.ons.iter().any(|handler| {
                crate::schedule::event_kind(&handler.target)
                    == Some(crate::schedule::EventKind::RunService)
            })
        })
    });
    if has_component_schedule {
        out.push_str("local __mint_component_batches: any = nil\n");
    } else {
        for (index, (event, method)) in scheduled_handlers.iter().enumerate() {
            out.push_str(&format!("local __mint_batch_{index} = __mint_Scheduler.register(\"{event}\", 0, {name}, \"{method}\", {}, \"{schedule_identity}\")\n", runtime.as_ref().is_some_and(|runtime| runtime.debug)));
        }
    }
    for owned in &schema.owned_fields {
        for method_name in &owned.delegates {
            let method = schema
                .methods
                .iter()
                .find(|method| method.name == *method_name)
                .invariant("resolved delegated method");
            let decl = param_decl(&method.params);
            let comma = if decl.is_empty() { "" } else { ", " };
            let args = method
                .params
                .iter()
                .map(|parameter| parameter.name.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            let returns = method.returns.as_deref().unwrap_or("()");
            out.push_str(&format!("function {name}.{method_name}(self: {name}Internal{comma}{decl}): {returns}\n    return self.{}:{method_name}({args})\nend\n", owned.name));
        }
    }
    if !schema.owned_fields.is_empty() {
        let owned = schema
            .owned_fields
            .iter()
            .map(|owned| format!("\"{}\"", owned.name))
            .collect::<Vec<_>>()
            .join(", ");
        out.push_str(&format!("{name}.__ownedFields = {{ {owned} }}\n"));
    }
    if used_as_parent {
        out.push_str(&format!(
            "function {name}.__fields(): any\n    return {{ {values} }}\nend\n"
        ));
        if schema.fields.iter().any(|field| field.ready) {
            out.push_str(&format!(
                "function {name}.__readyFields(self: {name}Internal)\n"
            ));
            for field in schema.fields.iter().filter(|field| field.ready) {
                out.push_str(&format!(
                    "    self.{} = __ready_{}(self)\n",
                    field.name, field.name
                ));
            }
            out.push_str("end\n");
        }
        if !handler_connections.is_empty() {
            out.push_str(&format!(
                "function {name}.__readyHandlers(self: {name}Internal)\n"
            ));
            let protect = runtime
                .as_ref()
                .is_some_and(|runtime| runtime.pooled_descendants);
            if protect {
                out.push_str("    local __mint_handler_generation = rawget(self :: any, \"__mintGeneration\")\n");
            }
            for connection in &handler_connections {
                let guard = if protect {
                    " or rawget(self :: any, \"__mintGeneration\") ~= __mint_handler_generation"
                } else {
                    ""
                };
                out.push_str(&format!(
                    "    {}\n",
                    connection.replace("__MINT_GENERATION_GUARD__", guard)
                ));
            }
            out.push_str("end\n");
        }
        if !scheduled_handlers.is_empty() || has_component_schedule {
            out.push_str(&format!(
                "function {name}.__scheduleJoin(self: {name}Internal)\n"
            ));
            if has_component_schedule {
                out.push_str("    __mint_Mint.componentJoin(__mint_Scheduler, __mint_component_batches, self)\n");
            } else {
                for index in 0..scheduled_handlers.len() {
                    out.push_str(&format!(
                        "    __mint_Scheduler.add(__mint_batch_{index}, self)\n"
                    ));
                }
            }
            out.push_str("end\n");
        }
        let mut entries = schema
            .methods
            .iter()
            .filter(|m| {
                matches!(
                    m.kind,
                    MethodKind::Public | MethodKind::Override | MethodKind::Static
                )
            })
            .map(|m| format!("{} = {name}.{}", m.name, m.name))
            .collect::<Vec<_>>()
            .join(", ");
        if runtime.is_some() {
            if !entries.is_empty() {
                entries.push_str(", ");
            }
            entries.push_str(&format!("Destroy = {name}.Destroy, HasTag = {name}.HasTag"));
        }
        if dynamic_tags {
            if !entries.is_empty() {
                entries.push_str(", ");
            }
            entries.push_str(&format!(
                "AddTag = {name}.AddTag, RemoveTag = {name}.RemoveTag"
            ));
        }
        out.push_str(&format!("{name}.__methods = {{ {entries} }}\n"));
    }
    let has_components = runtime
        .as_ref()
        .is_some_and(|runtime| !runtime.component_members.is_empty());
    if let Some(runtime) = &runtime {
        for (id, _) in runtime.components.iter().enumerate() {
            out.push_str(&format!("__mint_Mint.use({name}, __mint_component_{id})\n"));
        }
    }
    if let Some(runtime) = &runtime
        && (!runtime.interfaces.is_empty() || runtime.parent_has_interfaces)
    {
        let entries = runtime
            .interfaces
            .iter()
            .map(|interface| format!("[\"{}\"] = true", interface.name))
            .collect::<Vec<_>>()
            .join(", ");
        out.push_str(&format!("__mint_Mint.implement({name}, {{ {entries} }})\n"));
    }
    if has_component_phases {
        let own = phase_handlers
            .iter()
            .map(|(phase, method)| format!("{phase} = {name}.{method}"))
            .collect::<Vec<_>>()
            .join(", ");
        out.push_str(&format!(
            "__mint_Mint.componentPhases({name}, \"{schedule_identity}\", {{ {own} }})\n"
        ));
    }
    if has_component_schedule {
        let own = scheduled_handlers
            .iter()
            .map(|(event, method)| format!("{event} = {name}.{method}"))
            .collect::<Vec<_>>()
            .join(", ");
        out.push_str(&format!("__mint_component_batches = __mint_Mint.componentSchedule({name}, __mint_Scheduler, {}, \"{schedule_identity}\", {{ {own} }})\n", runtime.as_ref().is_some_and(|runtime| runtime.debug)));
    }
    if has_components {
        let own_destroy = if class
            .functions
            .iter()
            .any(|function| !function.handler && function.name == "_destroy")
        {
            format!("rawget({name}, \"_destroy\")")
        } else {
            "nil".to_owned()
        };
        out.push_str(&format!("local __mint_host_destroy: any = {own_destroy}\n{name}._destroy = function(self: any)\n    local root = not rawget(self, \"__mintCompositionDestroy\")\n    if root then rawset(self, \"__mintCompositionDestroy\", true) end\n    if __mint_host_destroy then __mint_host_destroy(self) end\n    local parent = rawget({name}, \"__parent\")\n    local parent_destroy = if parent then rawget(parent, \"_destroy\") else nil\n    if parent_destroy and not rawget(self, \"__parentDestroyCalled\") then parent_destroy(self); rawset(self, \"__parentDestroyCalled\", true) end\n    if root then __mint_Mint.componentDestroyAll({name}, self); rawset(self, \"__mintCompositionDestroy\", nil) end\nend\nif {name}.__methods then {name}.__methods._destroy = {name}._destroy end\n"));
    }
    let initialization = if parent.is_some() {
        let mut assignments = class
            .fields
            .iter()
            .zip(&schema.fields)
            .filter(|(_, f)| !f.is_static)
            .map(|(f, metadata)| {
                let expr = if metadata.ready {
                    "nil"
                } else {
                    f.initializer.as_deref().unwrap_or("nil")
                };
                let value = if field_uses_inline(f, expr) {
                    expr.to_owned()
                } else {
                    format!("__def_{}()", f.name)
                };
                format!("    __mint_fields.{} = {}\n", f.name, value)
            })
            .collect::<String>();
        for signal in &schema.signals {
            assignments.push_str(&format!(
                "    __mint_fields.{} = __mint_Signal.new()\n",
                signal.name
            ));
        }
        format!(
            "    local __mint_fields = (__mint_parent :: any).__fields()\n{assignments}    local self = (setmetatable(__mint_fields, {name}) :: any) :: {name}Internal\n"
        )
    } else if used_as_parent {
        format!(
            "    local self = (setmetatable({name}.__fields(), {name}) :: any) :: {name}Internal\n"
        )
    } else {
        format!(
            "    local self = (setmetatable({{ {values} }} :: any, {name}) :: any) :: {name}Internal\n"
        )
    };
    let initialization = if class.header.pooled {
        let take = format!(
            "    local self = (setmetatable({name}.__pool:Take(), {name}) :: any) :: {name}Internal\n"
        );
        let mut pooled = if parent.is_some() {
            let marker = format!(
                "    local self = (setmetatable(__mint_fields, {name}) :: any) :: {name}Internal\n"
            );
            initialization.replace(&marker, &format!("{take}    for __key, __value in pairs(__mint_fields :: any) do (self :: any)[__key] = __value end\n"))
        } else {
            let mut result = take;
            for (field, metadata) in class
                .fields
                .iter()
                .zip(&schema.fields)
                .filter(|(_, field)| !field.is_static)
            {
                let expr = if metadata.ready {
                    "nil"
                } else {
                    field.initializer.as_deref().unwrap_or("nil")
                };
                let value = if field_uses_inline(field, expr) {
                    expr.to_owned()
                } else {
                    format!("__def_{}()", field.name)
                };
                if field.synthetic {
                    result.push_str(&format!("    (self :: any).{} = {}\n", field.name, value));
                } else {
                    result.push_str(&format!("    self.{} = {}\n", field.name, value));
                }
            }
            for signal in &schema.signals {
                result.push_str(&format!("    self.{} = __mint_Signal.new()\n", signal.name));
            }
            result
        };
        pooled.push_str(&format!(
            "    local {generation_name} = rawget(self :: any, \"__mintGeneration\");\n"
        ));
        pooled
    } else {
        initialization
    };
    out.push_str(&format!(
        "function {name}.new({decl}): {exported_type}\n{initialization}"
    ));
    if binding_target.is_some() {
        // The `;` matters: the next generated statement may start with `(`
        // (`(self :: any).__creationTrace = ...`), and Luau reads
        // `__mint_target` followed by `(` on the next line as a call
        // ("Ambiguous syntax").
        out.push_str("    self.target = __mint_target;\n");
    }
    if has_components {
        out.push_str(&format!("    __mint_Mint.componentFields({name}, self)\n"));
    }
    let signal_names = parent
        .as_ref()
        .into_iter()
        .flat_map(|p| p.class.header.schema.signals.iter())
        .chain(schema.signals.iter())
        .map(|signal| format!("self.{} :: any", signal.name))
        .collect::<Vec<_>>();
    if has_components {
        out.push_str(&format!("    local __mint_signals = {{ {} }}\n    __mint_Mint.componentSignals({name}, self, __mint_signals);\n    (self :: any).__signals = __mint_signals;\n", signal_names.join(", ")));
    } else if !signal_names.is_empty() {
        out.push_str(&format!(
            "    (self :: any).__signals = {{ {} }}\n",
            signal_names.join(", ")
        ));
    }
    if runtime
        .as_ref()
        .is_some_and(|runtime| runtime.maid_require.is_some())
    {
        out.push_str("    self.maid = __mint_Maid.new() :: any\n");
    }
    if runtime.as_ref().is_some_and(|runtime| runtime.debug) {
        out.push_str(
            "    -- [mint:debug]\n    (self :: any).__creationTrace = debug.traceback(\"Mint instance created\", 2)\n",
        );
    }
    // Registration happens before `_init`, so values assigned there are carried
    // by the Create op rather than racing it (3.2.6, 3.4).
    if runtime
        .as_ref()
        .is_some_and(|runtime| runtime.replicated.is_some())
    {
        out.push_str(&format!("    {name}.__rregister(self)\n"));
    }
    if !init_hooks.is_empty() {
        out.push_str(&format!("    {name}.__plugin_init(self)\n"));
        if class.header.pooled {
            out.push_str(&format!("    if rawget(self :: any, \"__mintGeneration\") ~= {generation_name} or rawget(self :: any, \"__destroyed\") then return self end\n"));
        } else {
            out.push_str("    if rawget(self :: any, \"__destroyed\") then return self end\n");
        }
    }
    if has_components {
        let comma = if args.is_empty() { "" } else { ", " };
        out.push_str(&format!(
            "    __mint_Mint.componentInit({name}, self{comma}{args})\n"
        ));
    }
    if init.is_some() {
        out.push_str(&format!("    self:_init({args})\n"));
    }
    if class.header.pooled {
        out.push_str(&format!("    if rawget(self :: any, \"__mintGeneration\") ~= {generation_name} or rawget(self :: any, \"__destroyed\") then return self end\n"));
    }
    if tracked_tags {
        out.push_str("    if not rawget(self :: any, \"__destroyed\") then __mint_Mint.trackObject(self) end\n");
    }
    let has_ready_hook = class.functions.iter().any(|f| f.name == "_ready")
        || parent
            .as_ref()
            .is_some_and(|p| p.class.functions.iter().any(|f| f.name == "_ready"));
    let parent_ready = parent
        .as_ref()
        .is_some_and(|p| p.class.header.schema.fields.iter().any(|field| field.ready));
    let own_ready = schema.fields.iter().any(|field| field.ready);
    let parent_handlers = parent.as_ref().is_some_and(|parent| {
        parent
            .class
            .header
            .schema
            .ons
            .iter()
            .any(|handler| crate::schedule::event_kind(&handler.target).is_none())
    });
    let parent_scheduler = parent.as_ref().is_some_and(|parent| {
        parent.class.header.schema.ons.iter().any(|handler| {
            crate::schedule::event_kind(&handler.target)
                == Some(crate::schedule::EventKind::RunService)
        })
    }) || runtime
        .as_ref()
        .is_some_and(|runtime| runtime.parent_component_scheduler);
    if has_ready_hook
        || has_components
        || !ready_hooks.is_empty()
        || parent_ready
        || own_ready
        || parent_handlers
        || !handler_connections.is_empty()
        || parent_scheduler
        || !scheduled_handlers.is_empty()
    {
        if class.header.pooled {
            out.push_str(&format!(
                "    local {ready_thread_name} = task.spawn(function()\n"
            ));
        } else {
            out.push_str("    task.spawn(function()\n");
        }
        out.push_str("        if not __mint_Object.is(self) or rawget(self :: any, \"__destroyed\") then return end\n");
        if class.header.pooled {
            out.push_str(&format!("        if rawget(self :: any, \"__mintGeneration\") ~= {generation_name} then return end\n"));
        }
        if parent_ready {
            out.push_str("        (__mint_parent :: any).__readyFields(self)\n");
        }
        for field in schema.fields.iter().filter(|field| field.ready) {
            out.push_str(&format!(
                "        self.{} = __ready_{}(self)\n",
                field.name, field.name
            ));
        }
        if parent_handlers {
            out.push_str("        (__mint_parent :: any).__readyHandlers(self)\n");
        }
        for connection in &handler_connections {
            let guard = if class.header.pooled {
                format!(" or rawget(self :: any, \"__mintGeneration\") ~= {generation_name}")
            } else {
                String::new()
            };
            out.push_str(&format!(
                "        {}\n",
                connection.replace("__MINT_GENERATION_GUARD__", &guard)
            ));
        }
        if parent_scheduler {
            out.push_str("        (__mint_parent :: any).__scheduleJoin(self)\n");
        }
        if has_component_schedule {
            out.push_str("        __mint_Mint.componentJoin(__mint_Scheduler, __mint_component_batches, self)\n");
        } else {
            for index in 0..scheduled_handlers.len() {
                out.push_str(&format!(
                    "        __mint_Scheduler.add(__mint_batch_{index}, self)\n"
                ));
            }
        }
        if !ready_hooks.is_empty() {
            out.push_str(&format!("        {name}.__plugin_ready(self)\n"));
        }
        if has_components {
            out.push_str(&format!(
                "        __mint_Mint.componentReady({name}, self)\n"
            ));
        }
        if has_ready_hook {
            out.push_str("        self:_ready()\n");
        }
        out.push_str("    end)\n");
        if class.header.pooled {
            out.push_str(&format!("    if rawget(self :: any, \"__mintGeneration\") == {generation_name} and not rawget(self :: any, \"__destroyed\") then rawset(self :: any, \"__mintReadyThread\", {ready_thread_name}) elseif coroutine.status({ready_thread_name}) == \"suspended\" then task.cancel({ready_thread_name}) end\n"));
        }
    }
    out.push_str("    return self\nend\n");
    out.push_str(&format!("function {name}.is(obj: any): boolean\n    if type(obj) ~= \"table\" then return false end\n    local mt = getmetatable(obj) :: any\n    return mt == {name} or (type(mt) == \"table\" and mt.__parent == {name})\nend\nfunction {name}.cast(obj: any): {exported_type}?\n    if {name}.is(obj) then return obj :: {exported_type} end\n    return nil\nend\n"));
    let mut class_members = vec![
        format!("new: ({decl}) -> {exported_type}"),
        "is: (obj: any) -> boolean".into(),
        format!("cast: (obj: any) -> {exported_type}?"),
    ];
    if runtime.is_some() {
        class_members.push(format!("Destroy: (self: {exported_type}) -> ()"));
        class_members.push(format!(
            "HasTag: (self: {exported_type}, tag: string) -> boolean"
        ));
    }
    if dynamic_tags {
        class_members.push(format!(
            "AddTag: (self: {exported_type}, tag: string) -> ()"
        ));
        class_members.push(format!(
            "RemoveTag: (self: {exported_type}, tag: string) -> ()"
        ));
    }
    for (field, ty) in schema
        .fields
        .iter()
        .zip(&types)
        .filter(|(f, _)| f.is_static && !f.private)
    {
        class_members.push(format!("{}: {}", field.name, ty));
    }
    if let Some(parent) = &parent {
        for method in parent.class.header.schema.methods.iter().filter(|m| {
            matches!(m.kind, MethodKind::Public | MethodKind::Override)
                && !schema.methods.iter().any(|own| own.name == m.name)
        }) {
            let args = param_decl(&method.params);
            let comma = if args.is_empty() { "" } else { ", " };
            class_members.push(format!(
                "{}: (self: {exported_type}{comma}{args}) -> {}",
                method.name,
                method.returns.as_deref().unwrap_or("()")
            ));
        }
    }
    if let Some(parent) = &parent {
        for method in parent.class.header.schema.methods.iter().filter(|m| {
            matches!(m.kind, MethodKind::Static)
                && !schema.methods.iter().any(|own| own.name == m.name)
        }) {
            class_members.push(format!(
                "{}: ({}) -> {}",
                method.name,
                param_decl(&method.params),
                method.returns.as_deref().unwrap_or("()")
            ));
        }
    }
    for method in schema
        .methods
        .iter()
        .filter(|m| matches!(m.kind, MethodKind::Public | MethodKind::Override))
    {
        if let Some(epi) = fn_epilogues.get(&method.name) {
            class_members.push(epi.format_method(&method.name, Some(exported_type)));
        } else {
            let args = param_decl(&method.params);
            let comma = if args.is_empty() { "" } else { ", " };
            class_members.push(format!(
                "{}: (self: {exported_type}{comma}{args}) -> {}",
                method.name,
                method.returns.as_deref().unwrap_or("()")
            ));
        }
    }
    for method in schema
        .methods
        .iter()
        .filter(|m| matches!(m.kind, MethodKind::Static))
    {
        if let Some(epi) = fn_epilogues.get(&method.name) {
            class_members.push(epi.format_method(&method.name, None));
        } else {
            class_members.push(format!(
                "{}: ({}) -> {}",
                method.name,
                param_decl(&method.params),
                method.returns.as_deref().unwrap_or("()")
            ));
        }
    }
    for snippet in &epilogue_hooks {
        out.push_str(snippet);
        if !snippet.ends_with('\n') {
            out.push('\n');
        }
    }
    if let Some(target) = binding_target
        && runtime
            .as_ref()
            .is_some_and(|runtime| runtime.binding_require.is_some())
    {
        out.push_str(&format!(
            "__mint_Binding.register({name}, {target}, \"{name}\")\n"
        ));
    }
    if !epilogue_checks.is_empty() {
        out.push_str(&epilogue_checks);
    }
    out.push_str(&format!(
        "type {name}Class = {{ {} }}\nreturn {name} :: {name}Class\n",
        class_members.join(", ")
    ));
    Ok((out, class, mapping))
}

/// Rewrite synthetic `type __mint_* = <rhs>;` aliases in a `luau-lsp` diagnostic
/// message back to the author's compact Luau type so internal codegen names
/// (`__mint_fty_*`, `__mint_sty_*`, `__mint_mp_*`, `__mint_mr_*`, `__mint_sig_*`,
/// etc.) never leak into `mint check` or `mint lsp` diagnostics.
pub fn humanize_mint_type_aliases(generated: &str, message: &str) -> String {
    if !message.contains("__mint_") {
        return message.to_owned();
    }
    let aliases = collect_mint_type_aliases(generated);
    if aliases.is_empty() {
        return message.to_owned();
    }
    replace_whole_word_aliases(message, &aliases)
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn collect_mint_type_aliases(generated: &str) -> std::collections::BTreeMap<String, String> {
    let mut map = std::collections::BTreeMap::new();
    let bytes = generated.as_bytes();
    let needle = b"type __mint_";
    let mut search = 0usize;
    while search + needle.len() <= bytes.len() {
        let Some(rel) = generated[search..].find("type __mint_") else {
            break;
        };
        let pos = search + rel;
        search = pos + needle.len();
        if pos > 0 && is_ident_byte(bytes[pos - 1]) {
            continue;
        }
        let name_start = pos + 5; // skip `"type "`
        let mut cur = name_start;
        while cur < bytes.len() && is_ident_byte(bytes[cur]) {
            cur += 1;
        }
        let alias = &generated[name_start..cur];
        while cur < bytes.len() && bytes[cur].is_ascii_whitespace() {
            cur += 1;
        }
        if cur >= bytes.len() || bytes[cur] != b'=' {
            continue;
        }
        cur += 1;
        while cur < bytes.len() && bytes[cur].is_ascii_whitespace() {
            cur += 1;
        }
        let rhs_start = cur;
        let mut depth = 0i32;
        let mut quote: Option<u8> = None;
        while cur < bytes.len() {
            let b = bytes[cur];
            match quote {
                Some(_) if b == b'\\' => {
                    cur += 2;
                    continue;
                }
                Some(q) if b == q => quote = None,
                Some(_) => {}
                None => match b {
                    b'"' | b'\'' | b'`' => quote = Some(b),
                    b'(' | b'{' | b'[' | b'<' => depth += 1,
                    b')' | b'}' | b']' => depth = (depth - 1).max(0),
                    b'>' if cur == 0 || bytes[cur - 1] != b'-' => depth = (depth - 1).max(0),
                    b';' if depth == 0 => break,
                    _ => {}
                },
            }
            cur += 1;
        }
        if cur < bytes.len() && bytes[cur] == b';' {
            let compact = generated[rhs_start..cur]
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            if !compact.is_empty() {
                map.insert(alias.to_owned(), compact);
            }
        }
    }
    // Resolve nested `__mint_*` references inside composite aliases (up to 4 passes).
    for _ in 0..4 {
        let snapshot = map.clone();
        let mut changed = false;
        for val in map.values_mut() {
            if val.contains("__mint_") {
                let next = replace_whole_word_aliases(val, &snapshot);
                if next != *val {
                    *val = next;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    map
}

fn replace_whole_word_aliases(
    input: &str,
    aliases: &std::collections::BTreeMap<String, String>,
) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut last = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i..].starts_with(b"__mint_") && (i == 0 || !is_ident_byte(bytes[i - 1])) {
            let start = i;
            while i < bytes.len() && is_ident_byte(bytes[i]) {
                i += 1;
            }
            let ident = &input[start..i];
            if let Some(replacement) = aliases.get(ident) {
                out.push_str(&input[last..start]);
                out.push_str(replacement);
                last = i;
            }
        } else {
            i += 1;
        }
    }
    out.push_str(&input[last..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn binding_constructor_sets_typed_target_before_init() {
        let source =
            "@client\n@bind(Enemy)\nclassName View\nfunc _init()\n print(target.Id)\nend\n";
        let plugins =
            crate::plugins::PluginSet::load(Path::new("."), &["replication".into()]).unwrap();
        let imports = [Import {
            name: "Enemy",
            require: "require(script.Parent.EnemyReplica)",
            facade: false,
            replica: true,
        }];
        let runtime = || Runtime {
            object_require: "require(script.Parent.Object)",
            plugins: &plugins,
            pool_require: None,
            pooled_descendants: false,
            maid_require: None,
            signal_require: None,
            scheduler_require: None,
            schedule_require: None,
            mint_require: None,
            strict_tags: None,
            tag_classes: &[],
            enums: &[],
            builtins: &[],
            components: &[],
            interfaces: &[],
            narrow_types: &[],
            parent_has_interfaces: false,
            resolved_schema: None,
            component_members: &[],
            own_component_members: &[],
            parent_component_scheduler: false,
            reactive_systems: &[],
            read_modifier: false,
            debug: false,
            replication_require: None,
            binding_require: Some("require(script.Parent.Binding)"),
            replicated: None,
        };
        let (output, _, _) = compile_project(
            Path::new("View.mint"),
            source,
            None,
            None,
            false,
            &imports,
            &[],
            &[],
            Some(runtime()),
        )
        .unwrap();
        assert!(output.contains("function View.new(__mint_target: Enemy): View"));
        assert!(output.contains("type Enemy = Enemy.EnemyReplica"));
        assert!(output.contains("__mint_Binding.register(View, Enemy, \"View\")"));
        assert!(
            output.find("self.target = __mint_target").unwrap()
                < output.find("self:_init()").unwrap()
        );
        // The assignment ends in `;`. In a debug build the next statement is
        // `(self :: any).__creationTrace = ...`, and without the `;` Luau
        // reads the two lines as one call ("Ambiguous syntax"): found by
        // the "Bind replica" snippet in Round 8, with the real luau-lsp.
        assert!(
            output.contains("    self.target = __mint_target;\n"),
            "{output}"
        );
        for statement in [
            "target = nil",
            "self.target = nil",
            "self[\"target\"] = nil",
            "target.Hp = 1",
            "self[key] = nil",
            "local alias = self",
            "local alias = target",
            "local alias = self[\"target\"]",
            "local alias = self[key]",
            "local alias = self[ [=[target]=] ]",
            "local alias = self[\"tar\\\\get\"]",
            "return target",
            "print(target)",
            "target:Destroy()",
        ] {
            let bad = format!(
                "@client\n@bind(Enemy)\nclassName View\nfunc Break(key: string)\n {statement}\nend\n"
            );
            let error = compile_project(
                Path::new("View.mint"),
                &bad,
                None,
                None,
                false,
                &imports,
                &[],
                &[],
                Some(runtime()),
            )
            .unwrap_err();
            assert_eq!(error.0[0].code, "MINT1501", "{statement}");
        }
    }

    #[test]
    fn class_instruments_visible_system_writes_but_not_shadowed_parameters() {
        let source = "func Touch()\n    Score.hp += 1\nend\nfunc Shadow(Score: any)\n    Score.hp += 1\nend\n";
        let plugins = crate::plugins::PluginSet::default();
        let systems = [ReactiveSystem {
            name: "Score",
            fields: vec!["hp".into()],
            enum_fields: vec![],
            replicated: None,
        }];
        let imports = [Import {
            name: "Score",
            require: "require(script.Parent.Score)",
            facade: false,
            replica: false,
        }];
        let runtime = Runtime {
            object_require: "require(script.Parent.Object)",
            plugins: &plugins,
            pool_require: None,
            pooled_descendants: false,
            maid_require: None,
            signal_require: None,
            scheduler_require: None,
            schedule_require: None,
            mint_require: None,
            strict_tags: None,
            tag_classes: &[],
            enums: &[],
            builtins: &[],
            components: &[],
            interfaces: &[],
            narrow_types: &[],
            parent_has_interfaces: false,
            resolved_schema: None,
            component_members: &[],
            own_component_members: &[],
            parent_component_scheduler: false,
            reactive_systems: &systems,
            read_modifier: false,
            debug: false,
            replication_require: None,
            binding_require: None,
            replicated: None,
        };
        let (output, _, _) = compile_project(
            Path::new("Hero.mint"),
            source,
            Some(Side::Shared),
            None,
            false,
            &imports,
            &[],
            &[],
            Some(runtime),
        )
        .unwrap();
        assert_eq!(
            output.matches("Score.HpChanged:Fire").count(),
            1,
            "{output}"
        );
        assert!(output.contains("Score.hp += 1"));
        assert!(full_moon::parse(&output).is_ok());
    }
    #[test]
    fn basic_class_preserves_lines_and_rewrites_fields() {
        let src = "--!strict\nclassName Warrior\nvar hp := 100\nfunc Damage(amount: number)\n    hp -= amount\nend\n";
        let (out, _) = compile(Path::new("Warrior.mint"), src, Some(Side::Shared)).unwrap();
        assert!(out.lines().nth(4).unwrap().contains("self.hp -= amount"));
        assert!(out.contains("export type Warrior"));
        assert!(full_moon::parse(&out).is_ok());
    }
    #[test]
    fn no_silent_unsupported_codegen() {
        let src = "signal Died()\n";
        assert!(compile(Path::new("A.mint"), src, Some(Side::Shared)).is_err());
    }
    #[test]
    fn plain_helpers_cannot_capture_fields() {
        let source = "local function helper()\n return hp\nend\nvar hp := 1\n";
        let error = compile(Path::new("A.mint"), source, Some(Side::Shared)).unwrap_err();
        assert_eq!(error.0[0].code, "MINT0310");
        assert_eq!((error.0[0].span.line, error.0[0].span.column), (2, 9));
    }
    #[test]
    fn narrowing_ignores_shadowed_type_names() {
        let path = Path::new("Shadow.mint");
        let source = "className Shadow\nlocal Enemy = {}\nfunc Test(x: any)\n if x is Enemy then print(x) end\nend\n";
        let class = parse_class(path, source, Some(Side::Shared)).unwrap();
        let function = &class.functions[0];
        assert!(visible_narrow_types(&class, source, function.header.start, &["Enemy"]).is_empty());
    }

    #[test]
    fn prepass_is_and_match_reach_body_resolver() {
        let source = "local State = { Idle = 'Idle' }\nvar state := 'Idle'\nfunc Check(value: any)\n local ok = value is State\n match state\n case State.Idle\n  print(ok)\n end\nend\n";
        let (output, _) = compile(Path::new("Example.mint"), source, Some(Side::Shared)).unwrap();
        assert!(output.contains("State.is(value)"));
        assert!(output.contains("local __mint_match_0 = self.state"));
        assert!(output.contains("if __mint_match_0 == State.Idle then"));
        assert!(full_moon::parse(&output).is_ok());
    }
    /// Round 7.1 M3: a file used to report the errors of its first broken
    /// function only. Functions are compiled one by one and an error in one
    /// says nothing about the next, so each reports its own.
    #[test]
    fn every_function_reports_its_own_errors() {
        let places = |source: &str| -> Vec<(&'static str, usize, usize)> {
            let errors = compile(Path::new("A.mint"), source, Some(Side::Shared))
                .unwrap_err()
                .normalized();
            errors
                .0
                .iter()
                .map(|error| (error.code, error.span.line, error.span.column))
                .collect()
        };
        // Two unknown names in two functions, one more in the first, and a
        // body that does not parse in a third.
        let source = "var hp := 1\nfunc One()\n print(first)\n print(second)\nend\nfunc Fine()\n print(hp)\nend\nfunc Two()\n print(third)\nend\nfunc Three()\n local x = +\nend\n";
        assert_eq!(
            places(source),
            [
                ("MINT0320", 3, 8),
                ("MINT0320", 4, 8),
                ("MINT0320", 10, 8),
                ("MINT0301", 13, 10),
            ]
        );
        // Negative controls. One broken function among good ones gives one
        // error: the good ones add none, before it or after it.
        let source = "var hp := 1\nfunc Fine()\n print(hp)\nend\nfunc Two()\n print(third)\nend\nfunc Also()\n hp += 1\nend\n";
        assert_eq!(places(source), [("MINT0320", 6, 8)]);
        // The same name unknown in two functions is two errors, not one.
        let source = "func One()\n print(gone)\nend\nfunc Two()\n print(gone)\nend\n";
        assert_eq!(places(source), [("MINT0320", 2, 8), ("MINT0320", 5, 8)]);
        // Nothing is generated from the functions that were fine.
        assert!(compile(Path::new("A.mint"), source, Some(Side::Shared)).is_err());
        // And with every function fine, the file compiles as before.
        let source = "var hp := 1\nfunc One()\n print(hp)\nend\nfunc Two()\n hp += 1\nend\n";
        let (output, _) = compile(Path::new("A.mint"), source, Some(Side::Shared)).unwrap();
        assert!(full_moon::parse(&output).is_ok());
    }

    #[test]
    fn unknown_names_and_parser_gate_have_distinct_codes_and_source_positions() {
        let source = "var hp := 1\nfunc Damage()\n print(hpp)\nend\n";
        let errors = compile(Path::new("A.mint"), source, Some(Side::Shared)).unwrap_err();
        assert_eq!(errors.0[0].code, "MINT0320");
        assert_eq!((errors.0[0].span.line, errors.0[0].span.column), (3, 8));
        let source = "func Damage()\n local x = +\nend\n";
        let errors = compile(Path::new("A.mint"), source, Some(Side::Shared)).unwrap_err();
        assert_eq!(errors.0[0].code, "MINT0301");
        // A body that does not parse is usually a syntax mistake and only
        // sometimes a parser gap, so there is no fix, only the two causes.
        assert_eq!(errors.0[0].certainty, crate::catalog::Certainty::Probable);
        assert!(errors.0[0].fix.is_empty());
        assert!(errors.0[0].causes[0].contains("syntax mistake"));
        assert!(errors.0[0].causes[1].contains("plain `.luau` module"));
    }
    #[test]
    fn private_functions_and_statics_are_lowered() {
        let source = "--!strict\nstatic var count := 0\nvar hp := 1\nfunc Damage(x: number)\n Bump(x)\nend\nprivate func Bump(x: number)\n hp += x\nend\nstatic func Total(): number\n return count\nend\n";
        let (out, _) = compile(Path::new("Hero.mint"), source, Some(Side::Shared)).unwrap();
        assert!(out.contains("local Bump = nil :: any"));
        assert!(out.contains("function Bump(self: HeroInternal, x: number)"));
        assert!(out.contains("Bump(self, x)"));
        assert!(out.contains("Hero.count = 0"));
        assert!(out.contains("return Hero.count"));
        assert!(!out.contains("Bump: (self:"));
        assert!(full_moon::parse(&out).is_ok());
    }
    #[test]
    fn static_function_rejects_instance_access() {
        let source = "var hp := 1\nstatic func Bad()\n print(hp)\nend\n";
        assert_eq!(
            compile(Path::new("Hero.mint"), source, Some(Side::Shared))
                .unwrap_err()
                .0[0]
                .code,
            "MINT0313"
        );
    }
    #[test]
    fn private_function_cannot_collide_with_file_local() {
        let source = "local Bump = 1\nprivate func Bump()\nend\n";
        assert_eq!(
            compile(Path::new("Hero.mint"), source, Some(Side::Shared))
                .unwrap_err()
                .0[0]
                .code,
            "MINT0311"
        );
    }
    #[test]
    fn identity_helpers_and_reserved_names() {
        let (out, _) =
            compile(Path::new("Hero.mint"), "var hp := 1\n", Some(Side::Shared)).unwrap();
        assert!(out.contains("function Hero.is(obj: any): boolean"));
        assert!(out.contains("function Hero.cast(obj: any): Hero?"));
        assert!(full_moon::parse(&out).is_ok());
        let error = compile(
            Path::new("Hero.mint"),
            "func cast()\nend\n",
            Some(Side::Shared),
        )
        .unwrap_err();
        assert_eq!(error.0[0].code, "MINT0101");
    }
    #[test]
    fn defaults_resolve_instance_and_static_context() {
        let source = "var hp := 1\nfunc Add(value: number = hp)\n hp += value\nend\n";
        let (out, _) = compile(Path::new("Hero.mint"), source, Some(Side::Shared)).unwrap();
        assert!(out.contains("then __mint_arg_0 = self.hp end"));
        let source = "var hp := 1\nstatic func Bad(value: number = hp)\n print(value)\nend\n";
        assert_eq!(
            compile(Path::new("Hero.mint"), source, Some(Side::Shared))
                .unwrap_err()
                .0[0]
                .code,
            "MINT0313"
        );
    }
    #[test]
    fn level_one_type_inference_is_syntactic_and_validated() {
        for (expr, ty) in [
            ("0xff", "number"),
            ("-2.5", "number"),
            ("true", "boolean"),
            ("'hi'", "string"),
            ("Vector3.zero", "Vector3"),
            ("Vector2.one", "Vector2"),
            ("CFrame.identity", "CFrame"),
            ("Vector3.new(1, 2, 3)", "Vector3"),
            ("CFrame.new()", "CFrame"),
            ("Color3.fromRGB(1, 2, 3)", "Color3"),
            ("UDim2.new(0, 0, 0, 0)", "UDim2"),
            ("Instance.new('Part')", "Part"),
        ] {
            assert_eq!(infer_type(expr, &[], &[]).as_deref(), Some(ty), "{expr}");
        }
        for expr in [
            "{}",
            "nil",
            "Instance.new('NotARealClass')",
            "Vector3.new() + something",
            "Vector3.zero.X",
            "other()",
        ] {
            assert_eq!(infer_type(expr, &[], &[]), None, "{expr}");
        }
        assert!(inline_default("Vector3.new(1, 2, 3)"));
        assert!(!inline_default("Vector3.new(getX(), 2, 3)"));
        assert!(!inline_default("Instance.new('Part')"));
    }
    #[test]
    fn static_initializers_resolve_static_members_and_reject_instance_members() {
        let source = "static var first := 1\nprivate static var second: number = first + 2\nstatic func Total(): number\n return second\nend\n";
        let (out, _) = compile(Path::new("Hero.mint"), source, Some(Side::Shared)).unwrap();
        assert!(out.contains("Hero.second = Hero.first + 2"));
        assert!(out.contains("return Hero.second"));
        let public = out
            .lines()
            .find(|l| l.starts_with("type HeroClass ="))
            .unwrap();
        assert!(!public.contains("second:"));
        let source = "var hp := 1\nstatic var bad: number = hp\n";
        assert_eq!(
            compile(Path::new("Hero.mint"), source, Some(Side::Shared))
                .unwrap_err()
                .0[0]
                .code,
            "MINT0313"
        );
    }
    #[test]
    fn unterminated_directive_does_not_swallow_prologue() {
        let source = "--!strict";
        let (out, _) = compile(Path::new("Empty.mint"), source, Some(Side::Shared)).unwrap();
        assert!(out.starts_with("--!strict\nlocal Empty"));
        assert!(full_moon::parse(&out).is_ok());
    }
    #[test]
    fn uninitialized_field_warnings_respect_simple_assignments_and_optional_types() {
        let src = "var absent: number\nvar assigned: string\nvar multi: boolean\nvar optional: string?\nvar untyped: any\nfunc _init()\n self.assigned, multi = 'ok', true\nend\n";
        let (output, class) = compile(Path::new("Warn.mint"), src, Some(Side::Shared)).unwrap();
        assert!(full_moon::parse(&output).is_ok());
        let warnings = initialization_warnings(Path::new("Warn.mint"), src, &class);
        assert_eq!(warnings.len(), 1);
        assert_eq!(warnings[0].code, "MINT0410");
        assert_eq!(warnings[0].span.line, 1);
        assert_eq!(warnings[0].severity, crate::diagnostics::Severity::Warning);
    }
    #[test]
    fn explicit_services_use_the_original_header_line() {
        let source = "--!strict\nservice Players, RunService\nfunc Count(): number\n return #Players:GetPlayers()\nend\n";
        let (out, _) = compile(Path::new("Hero.mint"), source, Some(Side::Shared)).unwrap();
        assert!(
            out.lines()
                .nth(1)
                .unwrap()
                .contains("local Players = game:GetService(\"Players\");")
        );
        assert!(
            out.lines()
                .nth(1)
                .unwrap()
                .contains("local RunService = game:GetService(\"RunService\");")
        );
        assert!(full_moon::parse(&out).is_ok());
    }
    #[test]
    fn infer_type_with_enums_handles_tables_enums_and_conservative_limits() {
        let classes = ["Enemy"];
        let aliases = ["Score".to_owned()];
        let enums = [("Mode".to_owned(), vec!["Idle".to_owned(), "Run".to_owned()])];

        let check = |expr: &str| infer_type_with_enums(expr, &classes, &aliases, &enums);
        assert_eq!(check("{ 1, 2, 3 }").as_deref(), Some("{number}"));
        assert_eq!(check("{ { 1 }, { 2 } }").as_deref(), Some("{{number}}"));
        assert_eq!(
            check("{ b = 2, a = 1 }").as_deref(),
            Some("{ a: number, b: number }")
        );
        assert_eq!(
            check("{ [\"y\"] = \"b\", [\"x\"] = \"a\" }").as_deref(),
            Some("{ x: string, y: string }")
        );
        assert_eq!(
            check("{ [\"x-y\"] = 1, [\"a b\"] = 2 }").as_deref(),
            Some("{ [string]: number }")
        );
        assert_eq!(check("{ [1] = \"ok\" }").as_deref(), Some("{string}"));
        assert_eq!(
            check("{ pos = { x = 0, y = 1 }, tags = { \"a\" } }").as_deref(),
            Some("{ pos: { x: number, y: number }, tags: {string} }")
        );
        assert_eq!(check("Mode.Idle").as_deref(), Some("Mode"));
        assert_eq!(check("Mode.Missing"), None);
        assert_eq!(check("1 + 2 * 3").as_deref(), Some("number"));
        assert_eq!(check("\"a\" .. \"b\"").as_deref(), Some("string"));
        assert_eq!(check("1 < 2").as_deref(), Some("boolean"));
        assert_eq!(check("not flag").as_deref(), Some("boolean"));
        assert_eq!(check("#\"hello\"").as_deref(), Some("number"));
        assert_eq!(check("#{ 1, 2 }").as_deref(), Some("number"));
        assert_eq!(check("#items"), None);
        assert_eq!(check("if ready then 1 else 2").as_deref(), Some("number"));
        assert_eq!(
            check("table.create(4, false)").as_deref(),
            Some("{boolean}")
        );
        assert_eq!(check("math.clamp(x, 0, 1)").as_deref(), Some("number"));
        assert_eq!(check("tostring(42)").as_deref(), Some("string"));
        assert_eq!(check("tonumber(\"42\")").as_deref(), Some("number?"));

        // Conservative boundaries: never guess on empty, nil, mixed, frozen, or >8 depth.
        for ambiguous in [
            "{}",
            "nil",
            "{ 1, \"a\" }",
            "{ a = 1, 2 }",
            "{ [\"x\"] = 1, [\"x\"] = 2 }",
            "table.freeze({ a = 1 })",
            "if ready then 1 else \"no\"",
            "{{{{{{{{{ 1 }}}}}}}}}",
        ] {
            assert_eq!(check(ambiguous), None, "expected None for {ambiguous}");
        }
    }
}
