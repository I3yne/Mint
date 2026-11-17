//! Interface signatures are compile-time contracts, not executable bodies.
use crate::{
    config::valid_identifier,
    diagnostics::{Diagnostic, Result, Span},
    lexer::tokenize,
    schema::Parameter,
};
use std::{collections::BTreeSet, path::Path};

#[derive(Clone, Debug)]
pub struct InterfaceMember {
    pub name: String,
    pub signal: bool,
    pub params: Vec<Parameter>,
    pub returns: Option<String>,
    pub span: Span,
}
#[derive(Clone, Debug)]
pub struct InterfaceFile {
    pub name: String,
    pub members: Vec<InterfaceMember>,
    pub span: Span,
}

pub fn parse(path: &Path, source: &str) -> Result<InterfaceFile> {
    let tokens = tokenize(path, source)?;
    let mut lines: Vec<Vec<_>> = Vec::new();
    for token in tokens
        .iter()
        .filter(|token| !token.trivia && !token.text.is_empty())
    {
        if lines.len() < token.span.line {
            lines.resize_with(token.span.line, Vec::new);
        }
        lines[token.span.line - 1].push(token);
    }
    let mut lines = lines.into_iter().filter(|line| !line.is_empty());
    let err = |span: Span, message: &str| {
        Diagnostic::error(
            "MINT0101",
            path,
            source,
            span,
            message,
            "use interface Name with typed func/signal signatures and a closing end",
        )
    };
    let first = lines
        .next()
        .ok_or_else(|| err(Span::new(source, 0, 0), "missing interface declaration"))?;
    if first.len() != 2 || first[0].text != "interface" || !valid_identifier(first[1].text) {
        return Err(err(first[0].span.clone(), "invalid interface declaration").into());
    }
    let mut members = Vec::new();
    let mut names = BTreeSet::new();
    let mut closed = false;
    for line in lines {
        if closed {
            return Err(err(line[0].span.clone(), "code after interface end").into());
        }
        if line.len() == 1 && line[0].text == "end" {
            closed = true;
            continue;
        }
        if line.len() < 4
            || !matches!(line[0].text, "func" | "signal")
            || !valid_identifier(line[1].text)
            || line[2].text != "("
        {
            return Err(err(
                line[0].span.clone(),
                "interface allows only func and signal signatures",
            )
            .into());
        }
        if !names.insert(line[1].text) {
            return Err(err(line[1].span.clone(), "duplicate interface member").into());
        }
        let mut depth = 0i32;
        let mut close = None;
        for (i, token) in line.iter().enumerate().skip(2) {
            match token.text {
                "(" => depth += 1,
                ")" => {
                    depth -= 1;
                    if depth == 0 {
                        close = Some(i);
                        break;
                    }
                }
                _ => {}
            }
        }
        let close =
            close.ok_or_else(|| err(line[2].span.clone(), "unterminated interface parameters"))?;
        let params = crate::skeleton::parameters(path, source, &line[3..close])?;
        if params
            .iter()
            .any(|param| param.type_name.is_none() || param.default.is_some())
        {
            return Err(err(
                line[0].span.clone(),
                "interface parameters must have types and no defaults",
            )
            .into());
        }
        let returns = if close + 1 == line.len() {
            None
        } else {
            if line[0].text == "signal" || line[close + 1].text != ":" || close + 2 == line.len() {
                return Err(err(
                    line[close + 1].span.clone(),
                    "invalid interface return annotation",
                )
                .into());
            }
            Some(
                source[line[close + 2].span.start..line.last().unwrap().span.end]
                    .trim()
                    .to_owned(),
            )
        };
        for ty in params
            .iter()
            .filter_map(|param| param.type_name.as_deref())
            .chain(returns.iter().map(String::as_str))
        {
            if !full_moon::parse(&format!("type __InterfaceType = {ty}")).is_ok_and(|ast| {
                ast.nodes().stmts().count() == 1 && ast.nodes().last_stmt().is_none()
            }) {
                return Err(err(line[0].span.clone(), "invalid interface type annotation").into());
            }
        }
        members.push(InterfaceMember {
            name: line[1].text.to_owned(),
            signal: line[0].text == "signal",
            params,
            returns,
            span: line[1].span.clone(),
        });
    }
    if !closed {
        return Err(err(first[0].span.clone(), "interface is missing end").into());
    }
    Ok(InterfaceFile {
        name: first[1].text.to_owned(),
        members,
        span: first[1].span.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interface_signatures_and_diagnostics() {
        let path = Path::new("Damageable.mint");
        let source = "interface Damageable\nfunc TakeDamage(amount: number): boolean\nsignal Died(reason: string)\nend\n";
        let value = parse(path, source).unwrap();
        assert_eq!(
            (&*value.name, value.span.line, value.members.len()),
            ("Damageable", 1, 2)
        );
        assert_eq!(value.members[0].returns.as_deref(), Some("boolean"));
        assert!(value.members[1].signal);
        let parsed =
            crate::skeleton::parse_file(path, source, Some(crate::config::Side::Shared)).unwrap();
        assert!(matches!(parsed, crate::skeleton::ParsedFile::Interface(_)));
        let (index, parsed) = crate::project_loader::index_sources(
            &[(path.to_path_buf(), source.to_owned())],
            Some(crate::config::Side::Shared),
        )
        .unwrap();
        assert_eq!(
            index.resolve("Damageable", &crate::config::Side::Shared),
            Some(0)
        );
        assert_eq!(parsed[0].header.schema.methods[0].name, "TakeDamage");
        assert_eq!(parsed[0].header.schema.signals[0].name, "Died");
        for bad in [
            "interface X\nvar hp: number\nend\n",
            "interface X\nfunc Hit(x)\nend\n",
            "interface X\nfunc Hit(): number return 1\nend\n",
            "interface X\nfunc Hit(x: number = 1)\nend\n",
            "interface X\nfunc Hit()\n print(1)\nend\nend\n",
            "interface X\nfunc Hit()\nfunc Hit()\nend\n",
            "interface X\nsignal Gone(): number\nend\n",
            "interface X\nfunc Hit()\n",
        ] {
            assert!(parse(path, bad).is_err(), "{bad}");
        }
    }
}
