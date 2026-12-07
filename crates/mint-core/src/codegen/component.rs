//! Component descriptor emitter. Kept separate while host wiring is integrated.
use super::*;
use crate::invariant::Invariant;

/// Locate private instance accesses without touching strings or comments.
fn private_accesses(
    path: &Path,
    text: &str,
    schema: &crate::schema::ClassSchema,
    component_name: &str,
) -> Result<Vec<(usize, usize, String)>> {
    let tokens = tokenize(path, text)?;
    let words = tokens
        .iter()
        .filter(|t| !t.trivia && !t.text.is_empty())
        .collect::<Vec<_>>();
    let mut replacements = vec![];
    for (index, token) in words.iter().enumerate() {
        if token.text != "self" {
            continue;
        }
        let Some(separator) = words.get(index + 1) else {
            continue;
        };
        let Some(member) = words.get(index + 2) else {
            continue;
        };
        let bracket = separator.text == "["
            && member.kind == full_moon::tokenizer::TokenKind::StringLiteral
            && words.get(index + 3).is_some_and(|end| end.text == "]");
        if separator.text != "." && !bracket {
            continue;
        }
        let name = if bracket {
            member.text.trim_matches(['\"', '\''])
        } else {
            member.text
        };
        if schema
            .fields
            .iter()
            .any(|field| field.private && field.name == name)
        {
            let value = format!("{component_name}__{name}");
            replacements.push((
                member.span.start,
                member.span.end,
                if bracket {
                    format!("\"{value}\"")
                } else {
                    value
                },
            ));
        }
    }
    Ok(replacements)
}

fn mangle_expression(
    path: &Path,
    text: &str,
    schema: &crate::schema::ClassSchema,
    component_name: &str,
) -> Result<String> {
    let mut result = text.to_owned();
    for (start, end, replacement) in private_accesses(path, text, schema, component_name)?
        .into_iter()
        .rev()
    {
        result.replace_range(start..end, &replacement);
    }
    Ok(result)
}

/// An ordered child descriptor and its exported type name.
#[allow(
    dead_code,
    reason = "nested descriptor imports are wired by the build step"
)]
pub struct ComponentImport<'a> {
    pub require: &'a str,
    pub class: &'a ParsedClass,
}

#[allow(
    dead_code,
    clippy::too_many_arguments,
    reason = "descriptor emitter is integrated incrementally with explicit project context"
)]
pub(super) fn emit_basic_with_types(
    path: &Path,
    source: &str,
    class: &ParsedClass,
    imports: &[Import<'_>],
    components: &[ComponentImport<'_>],
    inferred_services: &[&str],
    packages: &[Import<'_>],
    signal_require: Option<&str>,
    enums: &[(String, Vec<String>)],
    debug: bool,
    narrow_types: &[&str],
) -> Result<(String, Vec<usize>)> {
    let schema = &class.header.schema;
    let component_name = schema.class_name.as_deref().unwrap_or(&schema.name);
    let mut fields: Vec<String> = schema.fields.iter().map(|f| f.name.clone()).collect();
    fields.extend(schema.signals.iter().map(|s| s.name.clone()));
    fields.extend(
        schema
            .requirements
            .iter()
            .filter(|r| r.kind == crate::schema::RequirementKind::Var)
            .map(|r| r.name.clone()),
    );
    let mut methods: Vec<String> = schema
        .methods
        .iter()
        .filter(|m| m.kind != MethodKind::Private)
        .map(|m| m.name.clone())
        .collect();
    methods.extend(
        schema
            .requirements
            .iter()
            .filter(|r| r.kind == crate::schema::RequirementKind::Func)
            .map(|r| r.name.clone()),
    );
    for child in components {
        let schema = &child.class.header.schema;
        fields.extend(
            schema
                .fields
                .iter()
                .filter(|field| !field.private && !field.is_static)
                .map(|field| field.name.clone()),
        );
        fields.extend(schema.signals.iter().map(|signal| signal.name.clone()));
        methods.extend(
            schema
                .methods
                .iter()
                .filter(|method| {
                    matches!(method.kind, MethodKind::Public | MethodKind::Override)
                        && !matches!(method.name.as_str(), "_init" | "_ready" | "_destroy")
                })
                .map(|method| method.name.clone()),
        );
    }
    let private: Vec<String> = schema
        .methods
        .iter()
        .filter(|m| m.kind == MethodKind::Private)
        .map(|m| m.name.clone())
        .collect();
    if schema.dynamic_tags || !schema.tracked_tags.is_empty() {
        return Err(err(
            path,
            source,
            Span::new(source, 0, 0),
            "MINT0101",
            "dynamic or tracked tags are not supported on Component mixins",
            "declare dynamic or tracked tags on the host instead",
        ));
    }
    if class.functions.iter().any(|f| f.kind == MethodKind::Static)
        || schema.fields.iter().any(|f| f.ready || f.is_static)
        || (!schema.signals.is_empty() && signal_require.is_none())
    {
        return Err(err(
            path,
            source,
            Span::new(source, 0, 0),
            "MINT0101",
            "component feature is not yet supported by this incremental descriptor emitter",
            "wait for the full component emitter",
        ));
    }
    let mut component_errors = Diagnostics::default();
    let mut reactive = Vec::new();
    let mut enum_reactive = Vec::new();
    for field in schema.fields.iter().filter(|f| f.reactive) {
        let ty = field
            .type_name
            .as_deref()
            .or(field.inferred_type.as_deref())
            .unwrap_or("");
        if !matches!(
            ty.trim(),
            "number" | "string" | "boolean" | "Vector2" | "Vector3"
        ) && !enums.iter().any(|(name, _)| name == ty.trim())
        {
            component_errors.extend(err(
                path,
                source,
                Span::line(source, field.line),
                "MINT0721",
                format!("reactive field '{}' has an unsupported type", field.name),
                "use a supported reactive type",
            ));
            continue;
        }
        reactive.push(field.name.clone());
        if enums.iter().any(|(name, _)| name == ty.trim()) {
            enum_reactive.push((field.name.clone(), ty.to_owned()));
        }
    }
    let context = ResolveContext {
        fields: &fields,
        methods: &methods,
        private_methods: &private,
        class_name: component_name,
        ..Default::default()
    };
    let mut edits = Vec::<Edit>::new();
    let tokens = tokenize(path, source)?;
    let header_lines = tokens
        .iter()
        .filter(|t| !t.trivia && !t.text.is_empty() && t.span.start < class.header.member_offset)
        .map(|t| t.span.line)
        .collect::<std::collections::BTreeSet<_>>();
    let mut offset = 0;
    for (line, text) in source.split_inclusive('\n').enumerate() {
        let end = offset + text.trim_end_matches('\n').len();
        if header_lines.contains(&(line + 1)) {
            edits.push(Edit {
                start: offset,
                end,
                text: String::new(),
                mapping: None,
            });
        }
        offset += text.len();
    }
    for range in class
        .annotation_ranges
        .iter()
        .chain(class.requirement_ranges.iter())
    {
        edits.push(super::erase_range_edit(source, range.clone()));
    }
    let mut signal_type_strings = Vec::with_capacity(schema.signals.len());
    for (sig_idx, signal) in schema.signals.iter().enumerate() {
        let range = class.signal_ranges.get(sig_idx).and_then(|r| r.as_ref());
        let pspans = class
            .signal_param_spans
            .get(sig_idx)
            .map(|v| v.as_slice())
            .unwrap_or(&[]);
        let (edit, types_str) = super::signal_edit_and_types(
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
    let mut field_type_overrides = std::collections::BTreeMap::new();
    for (field, decl) in schema.fields.iter().zip(&class.fields) {
        let resolved = if let Some(value) = &decl.initializer {
            let (raw_val, base, init_line) = if let Some(ir) = &decl.init_range {
                (
                    &source[ir.clone()],
                    ir.start,
                    Span::new(source, ir.start, ir.start).line,
                )
            } else {
                let b = decl.range.start + source[decl.range.clone()].rfind(value).unwrap_or(0);
                (value.as_str(), b, field.line)
            };
            match resolve_expression(path, source, base, init_line, raw_val, &context)
                .and_then(|r| mangle_expression(path, &r, schema, component_name))
            {
                Ok(mangled) => Some(mangled),
                Err(e) => {
                    component_errors.extend(e);
                    Some("nil".to_owned())
                }
            }
        } else {
            None
        };
        if !source[decl.range.clone()].contains('\n') {
            let value = resolved.unwrap_or_else(|| "nil".to_owned());
            edits.push(Edit {
                start: decl.range.start,
                end: decl.range.end,
                text: format!(
                    "local function __component_default_{}(self: any) return {} end",
                    field.name, value
                ),
                mapping: None,
            });
        } else {
            let mut b = super::EditBuilder::new(decl.range.start);
            let mut ret_annot = String::new();
            if let Some(tr) = &decl.type_range {
                let alias = format!("__mint_fty_{}", field.name);
                b.advance_newlines(source, tr.start);
                b.push_gen(tr.start, &format!("type {alias} = "));
                b.push_verbatim(source, tr.clone());
                b.push_gen(tr.end, "; ");
                ret_annot = format!(": {alias}");
                field_type_overrides.insert(field.name.clone(), alias);
            }
            if let (Some(ir), Some(res)) = (&decl.init_range, &resolved) {
                b.advance_newlines(source, ir.start);
                b.push_gen(
                    ir.start,
                    &format!(
                        "local function __component_default_{}(self: any){ret_annot} return ",
                        field.name
                    ),
                );
                b.push_resolved(source, ir.clone(), res);
                b.push_gen(ir.end, " end");
            } else {
                b.advance_newlines(source, decl.range.end);
                b.push_gen(
                    decl.range.end,
                    &format!(
                        "local function __component_default_{}(self: any) return nil end",
                        field.name
                    ),
                );
            }
            edits.push(b.finish(source, decl.range.end));
        }
    }
    let mut connections = Vec::new();
    let mut scheduled = Vec::new();
    let mut phases = Vec::new();
    let mut fn_epilogues: std::collections::BTreeMap<String, super::MultilineFnEpilogue> =
        std::collections::BTreeMap::new();
    for (function_index, f) in class.functions.iter().enumerate() {
        let outcome: Result<()> = (|| {
            let params = f
                .params
                .iter()
                .map(|p| ParamSpec {
                    name: p.name.clone(),
                    source_location: None,
                })
                .collect::<Vec<_>>();
            let is_phase = f.handler
                && crate::schedule::event_kind(&f.name) == Some(crate::schedule::EventKind::Phase);
            let function_context = ResolveContext {
                static_context: is_phase,
                ..context
            };
            let mut lowered =
                prepass::transform(path, &source[f.body.clone()], source, f.body.start)?;
            let visible_types = visible_narrow_types(class, source, f.header.start, narrow_types);
            let (narrowing, _) =
                crate::body::spike::narrowing_edits(&lowered, &params, &visible_types);
            lowered.append_edits(narrowing);
            let (wrapped, body_edits) = resolve_body_with_context_edits(
                &format!("\n{}", lowered.text),
                &function_context,
                &params,
                f.line,
            )
            .map_err(|errors| {
                Diagnostics(
                    errors
                        .into_iter()
                        .map(|d| {
                            Diagnostic::error(
                                d.code,
                                path,
                                source,
                                Span::at_line_column(source, d.location.line, d.location.column),
                                d.message,
                                "correct the component body",
                            )
                        })
                        .collect(),
                )
            })?;
            let prefix = format!(
                "{}local function __mint_body({}) ",
                "\n".repeat(f.line.saturating_sub(1)),
                f.params
                    .iter()
                    .map(|p| p.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            let mut body = wrapped
                .strip_prefix(&prefix)
                .and_then(|s| s.strip_suffix("\nend\n"))
                .and_then(|s| s.strip_prefix('\n'))
                .invariant("resolver wrapper")
                .to_owned();
            let mut mapping = (0..lowered.text.len())
                .map(|at| f.body.start + lowered.original_offset(at))
                .collect::<Vec<_>>();
            for edit in body_edits.iter().rev() {
                let start = edit.start - 1;
                let end = edit.end - 1;
                mapping.splice(
                    start..end,
                    std::iter::repeat_n(
                        f.body.start + lowered.original_offset(start),
                        edit.replacement.len(),
                    ),
                );
            }
            let inserts =
                crate::body::reactive::instrument(&body, &reactive, &enum_reactive, debug)
                    .map_err(|(at, dynamic)| {
                        let original = mapping.get(at).copied().unwrap_or(f.body.start);
                        err(
                            path,
                            source,
                            Span::new(source, original, original + 1),
                            if dynamic { "MINT0722" } else { "MINT0720" },
                            "unsupported reactive component assignment",
                            "use a single named field assignment",
                        )
                    })?;
            for insert in inserts.into_iter().rev() {
                let original = mapping.get(insert.offset).copied().unwrap_or(f.body.end);
                body.insert_str(insert.offset, &insert.text);
                mapping.splice(
                    insert.offset..insert.offset,
                    std::iter::repeat_n(original, insert.text.len()),
                );
            }
            let replacements = private_accesses(path, &body, schema, component_name)?;
            for (start, end, replacement) in replacements.into_iter().rev() {
                body.replace_range(start..end, &replacement);
                let original = mapping.get(start).copied().unwrap_or(f.body.start);
                mapping.splice(start..end, std::iter::repeat_n(original, replacement.len()));
            }
            edits.push(Edit {
                start: f.body.start,
                end: f.body.end,
                text: body,
                mapping: Some(mapping),
            });
            let mut effective_params = f.params.clone();
            if f.handler
                && crate::schedule::event_kind(&f.name)
                    == Some(crate::schedule::EventKind::RunService)
            {
                for (parameter, ty) in effective_params
                    .iter_mut()
                    .zip(crate::schedule::event_parameter_types(&f.name))
                {
                    if parameter.type_name.is_none() {
                        parameter.type_name = Some(ty);
                    }
                }
            } else if f.handler
                && let Some(signal) = schema.signals.iter().find(|signal| signal.name == f.name)
            {
                for (parameter, original) in effective_params.iter_mut().zip(&signal.params) {
                    if parameter.type_name.is_none() {
                        parameter.type_name = original.type_name.clone();
                    }
                }
            }
            let target = if is_phase {
                let callback = format!("__phase_{function_index}");
                phases.push((f.name.clone(), callback.clone()));
                format!("__component.{callback}")
            } else if f.handler
                && crate::schedule::event_kind(&f.name)
                    == Some(crate::schedule::EventKind::RunService)
            {
                let name = format!("__on_{function_index}");
                scheduled.push((f.name.clone(), name.clone()));
                format!("__component.{name}")
            } else if f.handler {
                let name = format!("__on_{function_index}");
                let signal = schema.signals.iter().any(|signal| signal.name == f.name);
                let target = if signal {
                    format!("self.{}", f.name)
                } else {
                    let base = f.header.start + source[f.header.clone()].find(&f.name).unwrap_or(0);
                    let target_line = Span::new(source, base, base).line;
                    let resolved =
                        resolve_expression(path, source, base, target_line, &f.name, &context)?;
                    mangle_expression(path, &resolved, schema, component_name)?
                };
                let callback = if let Some(field) = schema
                    .fields
                    .iter()
                    .find(|field| field.reactive && reactive_signal_name(&field.name) == f.name)
                {
                    format!(
                        "(self :: any).__reactive_{} = true; local ok, problem = pcall(__component.{name}, self, ...); (self :: any).__reactive_{} = nil; if not ok then error(problem, 0) end",
                        field.name, field.name
                    )
                } else {
                    format!("__component.{name}(self, ...)")
                };
                connections.push(format!("    do local generation = rawget(self :: any, \"__mintGeneration\"); self.maid:Connect(({target} :: any), function(...) if rawget(self :: any, \"__destroyed\") or rawget(self :: any, \"__destroying\") or rawget(self :: any, \"__mintGeneration\") ~= generation then return end; {callback} end) end\n"));
                format!("__component.{name}")
            } else if f.kind == MethodKind::Private {
                f.name.clone()
            } else {
                format!("__component.{}", f.name)
            };
            if !source[f.header.clone()].contains('\n') {
                let signature = signature_decl(&effective_params);
                let comma = if signature.is_empty() { "" } else { ", " };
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
                        let resolved = mangle_expression(path, &resolved, schema, component_name)?;
                        let arg = argument_name(&f.params, i);
                        let ty = p.type_name.as_deref().unwrap_or("any");
                        defaults.push_str(&format!(
                        " if {arg} == nil then {arg} = {resolved} end; local {}: {ty} = {arg} :: {ty}",
                        p.name
                    ));
                    }
                }
                edits.push(Edit {
                    start: f.header.start,
                    end: f.header.end,
                    text: if is_phase {
                        format!("function {target}({signature}){ret}{defaults}")
                    } else {
                        format!("function {target}(self: any{comma}{signature}){ret}{defaults}")
                    },
                    mapping: None,
                });
            } else {
                let self_ty = if is_phase { None } else { Some("any") };
                let (edit, fn_epi) = super::build_multiline_fn_header(
                    source,
                    function_index,
                    f,
                    &effective_params,
                    &target,
                    self_ty,
                    "",
                    |raw, base, def_line| {
                        let resolved =
                            resolve_expression(path, source, base, def_line, raw, &context)?;
                        mangle_expression(path, &resolved, schema, component_name)
                    },
                )?;
                edits.push(edit);
                if !f.handler {
                    fn_epilogues.insert(f.name.clone(), fn_epi);
                }
            }
            Ok(())
        })();
        if let Err(e) = outcome {
            component_errors.extend(e);
        }
    }
    component_errors.finish()?;
    edits.sort_by_key(|edit| edit.start);
    if edits.windows(2).any(|w| w[0].end > w[1].start) {
        return Err(err(
            path,
            source,
            Span::new(source, 0, 0),
            "MINT0101",
            "overlapping component edits",
            "report this compiler bug",
        ));
    }
    let mut out = source.to_owned();
    let mut mapping: Vec<_> = (0..source.len()).collect();
    for edit in edits.iter().rev() {
        if source[edit.start..edit.end].matches('\n').count() != edit.text.matches('\n').count() {
            return Err(err(
                path,
                source,
                Span::new(source, edit.start, edit.end),
                "MINT0101",
                "component edit changed line count",
                "report this compiler bug",
            ));
        }
        out.replace_range(edit.start..edit.end, &edit.text);
        mapping.splice(
            edit.start..edit.end,
            edit.mapping
                .clone()
                .unwrap_or_else(|| vec![edit.start; edit.text.len()]),
        );
    }
    let import_prologue = imports
        .iter()
        .map(|import| {
            let alias = if import.replica {
                format!("type {0} = {0}.{0}Replica; ", import.name)
            } else if import.facade {
                String::new()
            } else {
                format!("type {0} = {0}.{0}; ", import.name)
            };
            format!("local {} = {}; {alias}", import.name, import.require)
        })
        .collect::<String>();
    let mut services = class.header.services.clone();
    for service in inferred_services {
        if !services.iter().any(|existing| existing == service) {
            services.push((*service).to_owned());
        }
    }
    let services = services
        .iter()
        .map(|name| format!("local {name} = game:GetService(\"{name}\"); "))
        .collect::<String>();
    let packages = packages
        .iter()
        .map(|package| format!("local {} = {}; ", package.name, package.require))
        .collect::<String>();
    let nested_prologue = components
        .iter()
        .enumerate()
        .map(|(id, component)| format!("local __mint_component_{id} = {}; ", component.require))
        .collect::<String>();
    let prefix = format!(
        "local __component: any = {{}}; {import_prologue}{services}{packages}{nested_prologue}{}{}",
        private
            .iter()
            .map(|p| format!("local {p}: any; "))
            .collect::<String>(),
        signal_require
            .map(|r| format!("local __mint_Signal = {r}; "))
            .unwrap_or_default()
    );
    let mut insert = 0;
    for line in out.split_inclusive('\n') {
        if line.trim_start().starts_with("--!") {
            insert += line.len();
        } else {
            break;
        }
    }
    if insert == out.len() && insert > 0 && !out.ends_with('\n') {
        out.push('\n');
        mapping.push(source.len());
        insert += 1;
    }
    out.insert_str(insert, &prefix);
    mapping.splice(insert..insert, std::iter::repeat_n(insert, prefix.len()));
    let type_name = component_name;
    let file_stem_alias = if type_name != schema.name {
        format!("\nexport type {} = {type_name}", schema.name)
    } else {
        String::new()
    };
    let project_classes = imports.iter().map(|import| import.name).collect::<Vec<_>>();
    let aliases = file_type_aliases(class, source);
    let mut public = Vec::new();
    for (field, declaration) in schema
        .fields
        .iter()
        .zip(&class.fields)
        .filter(|(field, _)| !field.private && !field.is_static)
    {
        let ty = field_type_overrides
            .get(&field.name)
            .cloned()
            .or_else(|| field.type_name.clone())
            .or_else(|| field.inferred_type.clone())
            .or_else(|| {
                declaration.initializer.as_deref().and_then(|value| {
                    crate::codegen::infer_type_with_enums(value, &project_classes, &aliases, enums)
                })
            })
            .unwrap_or_else(|| "any".to_owned());
        public.push(format!("{}: {ty}", field.name));
    }
    for (sig_idx, signal) in schema.signals.iter().enumerate() {
        let params = signal_type_strings
            .get(sig_idx)
            .map(String::as_str)
            .unwrap_or("");
        public.push(format!("{}: __mint_Signal.Signal<{params}>", signal.name));
    }
    for method in schema.methods.iter().filter(|method| {
        matches!(method.kind, MethodKind::Public | MethodKind::Override)
            && !matches!(method.name.as_str(), "_init" | "_ready" | "_destroy")
    }) {
        if let Some(epi) = fn_epilogues.get(&method.name) {
            public.push(epi.format_method(&method.name, Some(type_name)));
        } else {
            let args = param_decl(&method.params);
            let comma = if args.is_empty() { "" } else { ", " };
            public.push(format!(
                "{}: (self: {type_name}{comma}{args}) -> {}",
                method.name,
                method.returns.as_deref().unwrap_or("()")
            ));
        }
    }
    let nested_types = components
        .iter()
        .enumerate()
        .map(|(id, component)| {
            format!(
                "__mint_component_{id}.{} & ",
                component.class.header.schema.name
            )
        })
        .collect::<String>();
    let mut tail = format!(
        "\nexport type {type_name} = {nested_types}{{ {} }}{file_stem_alias}\n__component.__components = {{ {} }}\n__component.__fields = function(self: any)\n",
        public.join(", "),
        (0..components.len())
            .map(|id| format!("__mint_component_{id}"))
            .collect::<Vec<_>>()
            .join(", ")
    );

    for field in &schema.fields {
        let key = if field.private {
            format!("{}__{}", component_name, field.name)
        } else {
            field.name.clone()
        };
        tail.push_str(&format!(
            "    self.{key} = __component_default_{}(self)\n",
            field.name
        ));
    }
    for signal in &schema.signals {
        tail.push_str(&format!("    self.{} = __mint_Signal.new()\n", signal.name));
    }
    tail.push_str("end\n");
    tail.push_str(&format!(
        "__component.__signalNames = {{ {} }}\n",
        schema
            .signals
            .iter()
            .map(|signal| format!("\"{}\"", signal.name))
            .collect::<Vec<_>>()
            .join(", ")
    ));
    if !connections.is_empty() {
        tail.push_str("__component.__connect = function(self: any)\n");
        for connection in &connections {
            tail.push_str(connection);
        }
        tail.push_str("end\n");
    }
    tail.push_str("__component.__tags = { ");
    for tag in &schema.tags {
        tail.push_str(&format!(
            "[{}] = true, ",
            serde_json::to_string(tag).invariant("tag string")
        ));
    }
    tail.push_str("}\n");
    tail.push_str("__component.__phases = { ");
    for (phase, callback) in &phases {
        tail.push_str(&format!("{phase} = __component.{callback}, "));
    }
    tail.push_str("}\n");
    tail.push_str("__component.__scheduled = { ");
    for (event, callback) in &scheduled {
        tail.push_str(&format!("{event} = __component.{callback}, "));
    }
    tail.push_str("}\n");
    tail.push_str("__component.__methods = { ");
    for method in &schema.methods {
        if matches!(method.kind, MethodKind::Public | MethodKind::Override)
            && !matches!(method.name.as_str(), "_init" | "_ready" | "_destroy")
        {
            tail.push_str(&format!("{} = __component.{}, ", method.name, method.name));
        }
    }
    tail.push_str("}\n");
    for hook in ["_init", "_ready", "_destroy"] {
        if schema.methods.iter().any(|m| m.name == hook) {
            tail.push_str(&format!("__component._{hook} = __component.{hook}\n"));
        }
    }
    tail.push_str("return __component\n");
    out.push_str(&tail);
    mapping.extend(std::iter::repeat_n(source.len(), tail.len()));
    Ok((out, mapping))
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
fn emit_basic(
    path: &Path,
    source: &str,
    class: &ParsedClass,
    imports: &[Import<'_>],
    components: &[ComponentImport<'_>],
    inferred_services: &[&str],
    packages: &[Import<'_>],
    signal_require: Option<&str>,
    enums: &[(String, Vec<String>)],
    debug: bool,
) -> Result<(String, Vec<usize>)> {
    emit_basic_with_types(
        path,
        source,
        class,
        imports,
        components,
        inferred_services,
        packages,
        signal_require,
        enums,
        debug,
        &[],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn descriptor_imports_nested_components_and_intersects_types() {
        let source = "extends Component\nclassName Outer\nuse Inner\nvar speed: number = 5\nfunc Read(): number\n    return hp\nend\n";
        let path = Path::new("Outer.mint");
        let class = parse_class(path, source, Some(Side::Shared)).unwrap();
        let inner = parse_class(
            Path::new("Inner.mint"),
            "extends Component\nclassName Inner\nvar hp: number = 1\n",
            Some(Side::Shared),
        )
        .unwrap();
        let nested = [ComponentImport {
            require: "require(\"./Inner\")",
            class: &inner,
        }];
        let (output, _) = emit_basic(
            path,
            source,
            &class,
            &[],
            &nested,
            &[],
            &[],
            None,
            &[],
            false,
        )
        .unwrap();
        assert!(output.contains("local __mint_component_0 = require(\"./Inner\")"));
        assert!(output.contains("export type Outer = __mint_component_0.Inner & { speed: number,"));
        assert!(output.contains("__component.__components = { __mint_component_0 }"));
        assert!(output.contains("return self.hp"));
        full_moon::parse(&output).unwrap();
    }

    #[test]
    fn unsupported_descriptor_forms_fail_instead_of_silently_disappearing() {
        for declaration in [
            "dynamic tags\n",
            "tracked tags Enemy\n",
            "static var count: number = 0\n",
            "@ready var value: number = 1\n",
            "static func Ping()\nend\n",
        ] {
            let source = format!("extends Component\nclassName Health\n{declaration}");
            let path = Path::new("Health.mint");
            let class = parse_class(path, &source, Some(Side::Shared)).unwrap();
            let error = emit_basic(path, &source, &class, &[], &[], &[], &[], None, &[], false)
                .expect_err("unsupported component feature must fail");
            assert_eq!(error.0[0].code, "MINT0101", "{declaration}");
        }
    }

    #[test]
    fn descriptor_exports_only_public_component_surface() {
        let source = "extends Component\nclassName Health\nprivate var hidden: number = 1\nvar hp: number = 100\nsignal Damaged(amount: number)\nfunc Hit(amount: number): boolean\n    return true\nend\n";
        let path = Path::new("Health.mint");
        let class = parse_class(path, source, Some(Side::Shared)).unwrap();
        let (output, _) = emit_basic(
            path,
            source,
            &class,
            &[],
            &[],
            &[],
            &[],
            Some("require(\"Signal\")"),
            &[],
            false,
        )
        .unwrap();
        let ty = output
            .lines()
            .find(|line| line.starts_with("export type Health ="))
            .unwrap();
        assert!(ty.contains("hp: number"));
        assert!(ty.contains("Damaged: __mint_Signal.Signal<number>"));
        assert!(ty.contains("Hit: (self: Health, amount: number) -> boolean"));
        assert!(!ty.contains("hidden"));
        full_moon::parse(&output).unwrap();
    }

    #[test]
    fn descriptor_connects_signal_handlers_during_ready() {
        let source = "extends Component\nclassName Health\nsignal Damaged(amount: number)\non Damaged(amount: number)\n    print(amount)\nend\n";
        let path = Path::new("Health.mint");
        let class = parse_class(path, source, Some(Side::Shared)).unwrap();
        let (output, _) = emit_basic(
            path,
            source,
            &class,
            &[],
            &[],
            &[],
            &[],
            Some("require(\"Signal\")"),
            &[],
            false,
        )
        .unwrap();
        assert!(
            output.contains("function __component.__on_0(self: any, amount: number)"),
            "{output}"
        );
        assert!(
            output.contains("self.maid:Connect((self.Damaged :: any)"),
            "{output}"
        );
        assert!(output.contains("__component.__on_0(self, ...)"), "{output}");
        full_moon::parse(&output).unwrap();
    }

    #[test]
    fn descriptor_instruments_reactive_fields_and_initializes_signals() {
        let source = "extends Component\nclassName Health\nreactive var hp: number = 100\nfunc Hit()\n    hp -= 1\nend\n";
        let path = Path::new("Health.mint");
        let class = parse_class(path, source, Some(Side::Shared)).unwrap();
        let (output, mapping) = emit_basic(
            path,
            source,
            &class,
            &[],
            &[],
            &[],
            &[],
            Some("require(\"Signal\")"),
            &[],
            false,
        )
        .unwrap();
        assert!(
            output.contains("self.HpChanged = __mint_Signal.new()"),
            "{output}"
        );
        assert!(
            output.contains("self.HpChanged:Fire(self.hp, __mint_old)"),
            "{output}"
        );
        assert_eq!(mapping.len(), output.len());
        full_moon::parse(&output).unwrap();
    }

    #[test]
    fn descriptor_mangles_private_accesses_in_defaults_and_literal_indexes() {
        let source = "extends Component\nclassName Health\nprivate var lastHit: number = 1\nvar copy: number = lastHit\nfunc Hit(value: number = lastHit)\n    self[\"lastHit\"] = value\n    print(\"self.lastHit\")\nend\n";
        let path = Path::new("Health.mint");
        let class = parse_class(path, source, Some(Side::Shared)).unwrap();
        let (output, _) =
            emit_basic(path, source, &class, &[], &[], &[], &[], None, &[], false).unwrap();
        assert!(
            output.contains("return self.Health__lastHit end"),
            "{output}"
        );
        assert!(
            output.contains("__mint_arg_0 = self.Health__lastHit"),
            "{output}"
        );
        assert!(
            output.contains("self[\"Health__lastHit\"] = value"),
            "{output}"
        );
        assert!(output.contains("print(\"self.lastHit\")"));
        full_moon::parse(&output).unwrap();
    }

    #[test]
    fn descriptor_preserves_methods_private_fields_and_source_mapping() {
        let source = "extends Component\nclassName Health\nrequires func Die()\nprivate var lastHit: number = 0\nvar hp: number = 100\nfunc Hit(amount: number)\n    hp -= amount\n    lastHit = hp\n    if hp <= 0 then Die() end\nend\n";
        let path = Path::new("Health.mint");
        let class = parse_class(path, source, Some(Side::Shared)).unwrap();
        let (output, mapping) =
            emit_basic(path, source, &class, &[], &[], &[], &[], None, &[], false).unwrap();
        assert!(output.contains("self.Health__lastHit = self.hp"));
        assert!(output.contains("self:Die()"));
        assert!(output.contains("self.Health__lastHit = __component_default_lastHit(self)"));
        assert_eq!(mapping.len(), output.len());
        let pos = output.find("self.hp -= amount").unwrap();
        assert_eq!(Span::new(source, mapping[pos], mapping[pos]).line, 7);
        full_moon::parse(&output).unwrap();
    }
}
