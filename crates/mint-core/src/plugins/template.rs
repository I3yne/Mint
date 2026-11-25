//! Small, deterministic, non-executable schema template language.
//! Supports {{ dotted.path }}, {% for x in dotted.path %}...{% endfor %},
//! and {% if dotted.path %}...{% else %}...{% endif %}.
use crate::invariant::Invariant;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, PartialEq)]
enum Node {
    Text(String),
    Value(String),
    For(String, String, Vec<Node>),
    If(String, Vec<Node>, Vec<Node>),
}
fn valid_path(path: &str) -> bool {
    !path.is_empty() && path.split('.').all(crate::config::valid_identifier)
}
fn parse_nodes(
    input: &str,
    cursor: &mut usize,
    depth: usize,
) -> Result<(Vec<Node>, Option<String>), String> {
    if depth > 32 {
        return Err("template nesting exceeds 32 levels".into());
    }
    let mut nodes = Vec::new();
    while *cursor < input.len() {
        let rest = &input[*cursor..];
        let next = [rest.find("{{"), rest.find("{%")]
            .into_iter()
            .flatten()
            .min();
        let Some(next) = next else {
            nodes.push(Node::Text(rest.into()));
            *cursor = input.len();
            break;
        };
        if next > 0 {
            nodes.push(Node::Text(rest[..next].into()));
            *cursor += next;
        }
        let rest = &input[*cursor..];
        if let Some(rest) = rest.strip_prefix("{{") {
            let end = rest.find("}}").ok_or("unclosed template expression")?;
            let expr = rest[..end].trim();
            if !valid_path(expr) {
                return Err(format!("invalid template expression '{expr}'"));
            }
            nodes.push(Node::Value(expr.into()));
            *cursor += 2 + end + 2;
            continue;
        }
        let rest = rest.strip_prefix("{%").invariant("found directive");
        let end = rest.find("%}").ok_or("unclosed template directive")?;
        let directive = rest[..end].trim().to_owned();
        *cursor += 2 + end + 2;
        if matches!(directive.as_str(), "endfor" | "endif" | "else") {
            return Ok((nodes, Some(directive)));
        }
        if let Some(header) = directive.strip_prefix("for ") {
            let (name, path) = header
                .split_once(" in ")
                .ok_or("expected 'for name in path'")?;
            let (name, path) = (name.trim(), path.trim());
            if !crate::config::valid_identifier(name) || !valid_path(path) {
                return Err("invalid for binding or path".into());
            }
            let (body, close) = parse_nodes(input, cursor, depth + 1)?;
            if close.as_deref() != Some("endfor") {
                return Err("missing endfor".into());
            }
            nodes.push(Node::For(name.into(), path.into(), body));
        } else if let Some(path) = directive.strip_prefix("if ") {
            let path = path.trim();
            if !valid_path(path) {
                return Err("invalid if path".into());
            }
            let (yes, close) = parse_nodes(input, cursor, depth + 1)?;
            let no = if close.as_deref() == Some("else") {
                let (no, close) = parse_nodes(input, cursor, depth + 1)?;
                if close.as_deref() != Some("endif") {
                    return Err("missing endif".into());
                }
                no
            } else if close.as_deref() == Some("endif") {
                Vec::new()
            } else {
                return Err("missing endif".into());
            };
            nodes.push(Node::If(path.into(), yes, no));
        } else {
            return Err(format!("unsupported template directive '{directive}'"));
        }
    }
    Ok((nodes, None))
}
fn lookup<'a>(path: &str, scopes: &'a [BTreeMap<String, Value>]) -> Result<&'a Value, String> {
    let mut parts = path.split('.');
    let first = parts.next().unwrap_or("");
    let mut value = scopes
        .iter()
        .rev()
        .find_map(|scope| scope.get(first))
        .ok_or_else(|| format!("unknown template variable '{first}'"))?;
    for part in parts {
        value = value
            .get(part)
            .ok_or_else(|| format!("unknown template path '{path}'"))?;
    }
    Ok(value)
}
fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(value) => *value,
        Value::String(value) => !value.is_empty(),
        Value::Array(value) => !value.is_empty(),
        Value::Object(value) => !value.is_empty(),
        Value::Number(value) => value.as_f64().is_some_and(|n| n != 0.0),
    }
}
fn render_nodes(
    nodes: &[Node],
    scopes: &mut Vec<BTreeMap<String, Value>>,
    output: &mut String,
) -> Result<(), String> {
    for node in nodes {
        match node {
            Node::Text(text) => output.push_str(text),
            Node::Value(path) => match lookup(path, scopes)? {
                Value::String(value) => output.push_str(value),
                Value::Number(value) => output.push_str(&value.to_string()),
                Value::Bool(value) => output.push_str(if *value { "true" } else { "false" }),
                Value::Null => return Err(format!("template value '{path}' is null")),
                _ => return Err(format!("template value '{path}' is not scalar")),
            },
            Node::For(name, path, body) => {
                let values = lookup(path, scopes)?
                    .as_array()
                    .ok_or_else(|| format!("template loop '{path}' is not a list"))?
                    .clone();
                for value in values {
                    scopes.push(BTreeMap::from([(name.clone(), value)]));
                    render_nodes(body, scopes, output)?;
                    scopes.pop();
                }
            }
            Node::If(path, yes, no) => {
                let body = if lookup(path, scopes).is_ok_and(truthy) {
                    yes
                } else {
                    no
                };
                render_nodes(body, scopes, output)?;
            }
        }
        if output.len() > 1_000_000 {
            return Err("rendered template exceeds one megabyte".into());
        }
    }
    Ok(())
}
pub fn render(template: &str, class: &Value) -> Result<String, String> {
    let (nodes, close) = parse_nodes(template, &mut 0, 0)?;
    if close.is_some() {
        return Err("unexpected closing template directive".into());
    }
    let mut scopes = vec![BTreeMap::from([("class".into(), class.clone())])];
    let mut result = String::new();
    render_nodes(&nodes, &mut scopes, &mut result)?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn schema_loops_nested_conditionals_and_lexical_scope() {
        let value = serde_json::json!({"name": "Thing", "fields": [{"name": "hp", "reactive": true}, {"name": "label", "reactive": false}]});
        assert_eq!(render("{{ class.name }}:{% for field in class.fields %}{% if field.reactive %}{{ field.name }}!{% else %}{{ field.name }}?{% endif %}{% endfor %}", &value).unwrap(), "Thing:hp!label?");
        assert!(render("{{ missing }}", &value).is_err());
        assert!(render("{% for x in class.fields %}{{ x.name }}", &value).is_err());
        assert!(render("{% endfor %}", &value).is_err());
        assert!(render("{{ class.name() }}", &value).is_err());
    }
}
