//! Scoped detection of runtime helper references for minimal automatic imports.
use crate::{
    body::{self, ParamSpec, prepass},
    diagnostics::{Diagnostic, Result, Span},
    parser::FileKind,
    project::ProjectIndex,
    skeleton::ParsedClass,
};
use std::{collections::BTreeSet, path::Path};

const NAMES: [&str; 3] = ["Timer", "Spring", "TweenHelper"];

pub fn used(
    path: &Path,
    source: &str,
    class: &ParsedClass,
    index: &ProjectIndex,
    parent: Option<&ParsedClass>,
    plugins: &crate::plugins::PluginSet,
) -> Result<Vec<String>> {
    let mut used = BTreeSet::new();
    let schema = &class.header.schema;
    let mut record = |name: &str, locals: &[String]| {
        if (NAMES.contains(&name) || plugins.module(name).is_some())
            && !locals.iter().any(|local| local == name)
            && !schema.fields.iter().any(|field| field.name == name)
            && !schema.methods.iter().any(|method| method.name == name)
            && !schema.signals.iter().any(|signal| signal.name == name)
            && !parent.is_some_and(|parent| {
                parent
                    .header
                    .schema
                    .fields
                    .iter()
                    .any(|field| field.name == name)
                    || parent
                        .header
                        .schema
                        .methods
                        .iter()
                        .any(|method| method.name == name)
            })
            && index.resolve(name, &schema.side).is_none()
        {
            used.insert(name.to_owned());
        }
    };
    let all_locals = crate::codegen::file_locals(class, source);
    let mut type_expression = |ty: &str, locals: &[String]| {
        let prefix = "type __MintBuiltinType = ";
        let chunk = format!("{prefix}{ty}");
        if let Some(refs) = body::type_references(&chunk) {
            for reference in refs {
                record(&reference.name, locals);
            }
        }
        if let Ok(refs) = body::typeof_value_references(&chunk, &[]) {
            for (name, _) in refs {
                record(&name, locals);
            }
        }
    };
    if class.header.kind == FileKind::Struct {
        let data = crate::data_file::parse(path, source)?;
        for member in &data.members {
            if let Some(ty) = member.type_name.as_deref() {
                type_expression(ty, &all_locals);
            }
        }
    }
    for field in &schema.fields {
        if let Some(ty) = field.type_name.as_deref() {
            type_expression(ty, &all_locals);
        }
    }
    for method in &schema.methods {
        for ty in method
            .params
            .iter()
            .filter_map(|p| p.type_name.as_deref())
            .chain(method.returns.as_deref())
        {
            type_expression(ty, &all_locals);
        }
    }
    for signal in &schema.signals {
        for ty in signal.params.iter().filter_map(|p| p.type_name.as_deref()) {
            type_expression(ty, &all_locals);
        }
    }
    for function in &class.functions {
        let locals = crate::codegen::file_locals_before(class, source, function.header.start);
        let params = function
            .params
            .iter()
            .map(|p| ParamSpec {
                name: p.name.clone(),
                source_location: None,
            })
            .collect::<Vec<_>>();
        let mut earlier_params = Vec::new();
        for parameter in &function.params {
            if let Some(default) = &parameter.default
                && let Ok(refs) = body::free_references(
                    &format!("\nreturn {default}"),
                    &earlier_params,
                    function.line,
                )
            {
                for reference in refs {
                    record(&reference.name, &locals);
                }
            }
            earlier_params.push(ParamSpec {
                name: parameter.name.clone(),
                source_location: None,
            });
        }
        if function.handler
            && function.name.contains('.')
            && let Ok(refs) =
                body::free_references(&format!("\nreturn {}", function.name), &[], function.line)
        {
            for reference in refs {
                record(&reference.name, &locals);
            }
        }
        let lowered = prepass::transform(
            path,
            &source[function.body.clone()],
            source,
            function.body.start,
        )?;
        if let Ok(refs) =
            body::free_references(&format!("\n{}", lowered.text), &params, function.line)
        {
            for reference in refs {
                record(&reference.name, &locals);
            }
        }
        let typed_body = format!("local function __mint_builtin()\n{}\nend", lowered.text);
        if let Ok(refs) = body::typeof_value_references(&lowered.text, &params) {
            for (name, _) in refs {
                record(&name, &locals);
            }
        }
        if let Some(refs) = body::type_references(&typed_body) {
            for reference in refs {
                record(&reference.name, &locals);
            }
        }
    }
    for (field, metadata) in class.fields.iter().zip(&schema.fields) {
        if let Some(value) = &field.initializer {
            let locals = crate::codegen::file_locals_before(class, source, field.range.start);
            if let Ok(refs) =
                body::free_references(&format!("\nreturn {value}"), &[], metadata.line)
            {
                for reference in refs {
                    record(&reference.name, &locals);
                }
            }
        }
    }
    for range in &class.passthrough {
        let locals = crate::codegen::file_locals_before(class, source, range.start);
        if let Ok(refs) = body::free_references(&format!("\n{}", &source[range.clone()]), &[], 1) {
            for reference in refs {
                record(&reference.name, &locals);
            }
        }
    }
    if class.header.kind == FileKind::Struct {
        let data = crate::data_file::parse(path, source)?;
        let locals: Vec<String> = data
            .members
            .iter()
            .map(|member| member.name.clone())
            .collect();
        for member in data.members {
            if let Some(default) = member.default
                && let Ok(refs) = body::free_references(&format!("\nreturn {default}"), &[], 1)
            {
                for reference in refs {
                    record(&reference.name, &locals);
                }
            }
        }
    }
    for phase in ["init", "ready", "destroy", "epilogue"] {
        for hook in plugins.render_hooks(path, source, schema, phase)? {
            if let Ok(refs) = body::free_references(&format!("\n{hook}"), &[], 1) {
                for reference in refs {
                    record(&reference.name, &all_locals);
                }
            }
        }
    }
    for name in &used {
        if let Some(module) = plugins.module(name)
            && !schema.side.sees(&module.side)
        {
            let span = crate::lexer::tokenize(path, source)?
                .iter()
                .find(|token| !token.trivia && token.text == name)
                .map_or_else(|| Span::new(source, 0, 0), |token| token.span.clone());
            let code = match schema.side {
                crate::config::Side::Shared => "MINT0903",
                crate::config::Side::Server => "MINT0902",
                crate::config::Side::Client => "MINT0901",
            };
            return Err(Diagnostic::error(
                code,
                path,
                source,
                span,
                format!(
                    "plugin module '{name}' is not visible on the {} side",
                    schema.side.as_str()
                ),
                "move this reference to a compatible side",
            )
            .into());
        }
    }
    Ok(used.into_iter().collect())
}
