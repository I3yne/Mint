//! System module emitter, developed separately from instance-class lowering.
//! The build pipeline deliberately does not call this until all System features
//! and lifecycle wiring have been integrated.
use super::*;
use crate::invariant::Invariant;

#[allow(
    dead_code,
    clippy::too_many_arguments,
    reason = "System emitter is being integrated incrementally"
)]
pub(super) fn emit_basic_with_types(
    path: &Path,
    source: &str,
    class: &ParsedClass,
    imports: &[Import<'_>],
    inferred_services: &[&str],
    packages: &[Import<'_>],
    signal_require: Option<&str>,
    maid_require: Option<&str>,
    reactive_systems: &[ReactiveSystem<'_>],
    enums: &[(String, Vec<String>)],
    debug: bool,
    replication: Option<(&crate::replication::ReplicatedClass, &str)>,
    narrow_types: &[&str],
) -> Result<(String, Vec<usize>)> {
    let schema = &class.header.schema;
    let name = &schema.name;
    let alias = schema.class_name.as_deref().filter(|alias| *alias != name);
    for (member, span) in class
        .fields
        .iter()
        .map(|field| (&field.name, &field.range))
        .chain(
            class
                .functions
                .iter()
                .filter(|function| !function.handler)
                .map(|function| (&function.name, &function.header)),
        )
    {
        if member.starts_with("__mint_") {
            return Err(err(
                path,
                source,
                Span::new(source, span.start, span.end),
                "MINT0101",
                format!("'{member}' is reserved for generated System machinery"),
                "rename the member",
            ));
        }
    }
    for (signal, range) in schema.signals.iter().zip(&class.signal_ranges) {
        if signal.name.starts_with("__mint_") {
            let range = range.clone().unwrap_or(0..0);
            return Err(err(
                path,
                source,
                Span::new(source, range.start, range.end),
                "MINT0101",
                format!(
                    "'{}' is reserved for generated System machinery",
                    signal.name
                ),
                "rename the signal",
            ));
        }
    }
    let unsupported = schema
        .fields
        .iter()
        .any(|f| f.ready || f.annotations.iter().any(|a| a != "replicated"))
        || (!schema.signals.is_empty() && signal_require.is_none())
        || (schema.uses_maid && maid_require.is_none())
        || schema.annotations.iter().any(|a| a != "replicated");
    if unsupported {
        return Err(err(
            path,
            source,
            Span::new(source, 0, 0),
            "MINT0101",
            "System feature not yet supported by the incremental emitter",
            "wait for System lifecycle and member support",
        ));
    }
    let mut fields = schema
        .fields
        .iter()
        .map(|f| f.name.clone())
        .collect::<Vec<_>>();
    fields.extend(schema.signals.iter().map(|signal| signal.name.clone()));
    if schema.uses_maid {
        fields.push("maid".to_owned());
    }
    let mut system_errors = Diagnostics::default();
    let reactive = schema
        .fields
        .iter()
        .filter(|field| field.reactive)
        .map(|field| field.name.clone())
        .collect::<Vec<_>>();
    let mut enum_reactive = Vec::new();
    for field in schema.fields.iter().filter(|field| field.reactive) {
        let signal = reactive_signal_name(&field.name);
        let ty = schema
            .signals
            .iter()
            .find(|item| item.name == signal)
            .and_then(|item| item.params.first())
            .and_then(|param| param.type_name.as_deref());
        if !ty.is_some_and(|ty| {
            matches!(
                ty.trim(),
                "number" | "string" | "boolean" | "Vector2" | "Vector3"
            ) || enums.iter().any(|(name, _)| name == ty.trim())
        }) {
            system_errors.extend(err(
                path,
                source,
                Span::line(source, field.line),
                "MINT0721",
                format!("reactive field '{}' has an unsupported type", field.name),
                "use number, string, boolean, Vector2, Vector3, or a supported enum",
            ));
            continue;
        }
        if let Some(ty) = ty.filter(|ty| enums.iter().any(|(name, _)| name == ty.trim())) {
            enum_reactive.push((field.name.clone(), ty.to_owned()));
        }
    }
    let methods = schema
        .methods
        .iter()
        .filter(|m| m.kind != MethodKind::Private)
        .map(|m| m.name.clone())
        .collect::<Vec<_>>();
    let private = schema
        .methods
        .iter()
        .filter(|m| m.kind == MethodKind::Private)
        .map(|m| m.name.clone())
        .collect::<Vec<_>>();
    let globals = known_globals_for(replication.is_some());
    let mut reserved_bindings = private.clone();
    reserved_bindings.push(name.clone());
    if let Some(alias) = alias {
        reserved_bindings.push(alias.to_owned());
    }
    for conflicting in file_locals(class, source)
        .into_iter()
        .filter(|local| reserved_bindings.contains(local) || local.starts_with("__mint_"))
    {
        let token = tokenize(path, source)?.into_iter().find(|token| {
            !token.trivia
                && token.text == conflicting
                && token.span.start >= class.header.member_offset
        });
        system_errors.extend(err(
            path,
            source,
            token.map(|token| token.span).unwrap_or_default(),
            "MINT0311",
            format!("file-local binding '{conflicting}' conflicts with a generated System binding"),
            "rename the binding",
        ));
    }
    let mut locals = private.clone();
    if let Some(alias) = alias {
        locals.push(alias.to_owned());
    }
    locals.extend(imports.iter().map(|import| import.name.to_owned()));
    let mut services = class.header.services.clone();
    for service in inferred_services {
        if !services.iter().any(|name| name == service) {
            services.push((*service).to_owned());
        }
    }
    locals.extend(services.iter().cloned());
    locals.extend(packages.iter().map(|package| package.name.to_owned()));
    let context = ResolveContext {
        static_fields: &fields,
        static_methods: &methods,
        reserved_bindings: &reserved_bindings,
        file_locals: &locals,
        known_globals: &globals,
        class_name: name,
        static_context: true,
        check_unknown: true,
        ..Default::default()
    };
    // Plain Luau helpers are preserved verbatim, so reject bare member captures
    // instead of emitting accidental globals inside them.
    for range in &class.passthrough {
        let declaration = &source[range.clone()];
        let tokens = tokenize(path, declaration)?;
        let words = tokens
            .iter()
            .filter(|token| !token.trivia && !token.text.is_empty())
            .collect::<Vec<_>>();
        if words.first().is_some_and(|token| token.text == "local")
            && words.get(1).is_some_and(|token| token.text == "function")
        {
            let line = Span::new(source, range.start, range.end).line;
            let body = if line == 1 {
                declaration.to_owned()
            } else {
                format!("\n{declaration}")
            };
            if let Err(errors) =
                resolve_body_with_methods(&body, &fields, &methods, &[], line.saturating_sub(1))
            {
                system_errors.extend(Diagnostics(
                    errors
                        .into_iter()
                        .map(|diagnostic| {
                            Diagnostic::error(
                                "MINT0310",
                                path,
                                source,
                                Span::at_line_column(
                                    source,
                                    diagnostic.location.line,
                                    diagnostic.location.column,
                                ),
                                diagnostic.message,
                                "use a private func or pass values explicitly",
                            )
                        })
                        .collect(),
                ));
            }
        }
    }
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
    for range in &class.annotation_ranges {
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
            true,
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
            let mut scoped_locals = locals.clone();
            scoped_locals.extend(file_locals_before(class, source, decl.range.start));
            let field_context = ResolveContext {
                file_locals: &scoped_locals,
                ..context
            };
            match resolve_expression(path, source, base, init_line, raw_val, &field_context) {
                Ok(r) => Some(r),
                Err(e) => {
                    system_errors.extend(e);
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
                text: format!("{name}.{} = {value}", field.name),
                mapping: None,
            });
        } else {
            let mut b = super::EditBuilder::new(decl.range.start);
            let mut fty_alias = None;
            if let Some(tr) = &decl.type_range {
                let alias = format!("__mint_fty_{}", field.name);
                b.advance_newlines(source, tr.start);
                b.push_gen(tr.start, &format!("type {alias} = "));
                b.push_verbatim(source, tr.clone());
                b.push_gen(tr.end, "; ");
                field_type_overrides.insert(field.name.clone(), alias.clone());
                fty_alias = Some(alias);
            }
            if let (Some(ir), Some(res)) = (&decl.init_range, &resolved) {
                b.advance_newlines(source, ir.start);
                if let Some(alias) = fty_alias {
                    let vname = format!("___sdef_{}", field.name);
                    b.push_gen(ir.start, &format!("local {vname}: {alias} = "));
                    b.push_resolved(source, ir.clone(), res);
                    b.push_gen(ir.end, &format!("; {name}.{} = {vname}", field.name));
                } else {
                    b.push_gen(ir.start, &format!("{name}.{} = ", field.name));
                    b.push_resolved(source, ir.clone(), res);
                }
            } else {
                b.advance_newlines(source, decl.range.end);
                b.push_gen(decl.range.end, &format!("{name}.{} = nil", field.name));
            }
            edits.push(b.finish(source, decl.range.end));
        }
    }
    let mut connections = Vec::new();
    let mut lifecycle_handlers: Vec<(String, String)> = Vec::new();
    let mut scheduled_handlers: Vec<(String, String)> = Vec::new();
    let mut fn_epilogues: std::collections::BTreeMap<String, super::MultilineFnEpilogue> =
        std::collections::BTreeMap::new();
    let mut epilogue_checks = String::new();
    for (handler_index, f) in class.functions.iter().enumerate() {
        let outcome: Result<()> = (|| {
            let mut effective_params = f.params.clone();
            if f.handler {
                if let Some(signal) = schema.signals.iter().find(|signal| signal.name == f.name) {
                    for (parameter, original) in effective_params.iter_mut().zip(&signal.params) {
                        if parameter.type_name.is_none() {
                            parameter.type_name = original.type_name.clone();
                        }
                    }
                }
                let event_name = f.name.as_str();
                if crate::schedule::event_kind(event_name)
                    == Some(crate::schedule::EventKind::RunService)
                {
                    for (parameter, ty) in effective_params
                        .iter_mut()
                        .zip(crate::schedule::event_parameter_types(event_name))
                    {
                        if parameter.type_name.is_none() {
                            parameter.type_name = Some(ty);
                        }
                    }
                }
            }
            let mut scoped_locals = locals.clone();
            scoped_locals.extend(file_locals_before(class, source, f.header.start));
            let function_context = ResolveContext {
                file_locals: &scoped_locals,
                ..context
            };
            let signature_tokens = tokenize(path, &source[f.header.clone()])?;
            let params = f
                .params
                .iter()
                .map(|p| ParamSpec {
                    name: p.name.clone(),
                    source_location: signature_tokens
                        .iter()
                        .find(|token| !token.trivia && token.text == p.name)
                        .map(|token| {
                            let span = Span::new(
                                source,
                                f.header.start + token.span.start,
                                f.header.start + token.span.end,
                            );
                            SourceLocation {
                                line: span.line,
                                column: span.column,
                            }
                        }),
                })
                .collect::<Vec<_>>();
            let body_source = &source[f.body.clone()];
            let preliminary = prepass::transform(path, body_source, source, f.body.start)?;
            let mut shadowed = file_locals_before(class, source, f.header.start);
            if let Ok(bound) =
                crate::body::bound_names(&format!("\n{}", preliminary.text), &params, f.line)
            {
                shadowed.extend(bound);
            }
            let visible_enums = enums
                .iter()
                .filter(|(name, _)| !shadowed.contains(name))
                .cloned()
                .collect::<Vec<_>>();
            let mut lowered = prepass::transform_with_enums(
                path,
                body_source,
                source,
                f.body.start,
                &visible_enums,
                debug,
            )?;
            let visible_types = visible_narrow_types(class, source, f.header.start, narrow_types);
            let (narrowing, _) =
                crate::body::spike::narrowing_edits(&lowered, &params, &visible_types);
            lowered.append_edits(narrowing);
            let wrapped = format!("\n{}", lowered.text);
            let (output, body_edits) =
                resolve_body_with_context_edits(&wrapped, &function_context, &params, f.line)
                    .map_err(|errors| {
                        Diagnostics(
                            errors
                                .into_iter()
                                .map(|d| {
                                    Diagnostic::error(
                                        d.code,
                                        path,
                                        source,
                                        if d.location.line <= f.line {
                                            Span::at_line_column(
                                                source,
                                                d.location.line,
                                                d.location.column,
                                            )
                                        } else {
                                            lowered.original_span(
                                                source,
                                                f.body.start,
                                                d.location.line - f.line,
                                                d.location.column,
                                            )
                                        },
                                        d.message,
                                        "use a valid System member or local name",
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
            let body = output
                .strip_prefix(&prefix)
                .and_then(|s| s.strip_suffix("\nend\n"))
                .and_then(|s| s.strip_prefix('\n'))
                .invariant("resolver wrapper");
            let mut mapping = (0..lowered.text.len())
                .map(|offset| f.body.start + lowered.original_offset(offset))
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
            assert_eq!(body.len(), mapping.len());
            let mut inserts = crate::body::reactive::instrument_for_root(
                body,
                &reactive,
                &enum_reactive,
                debug,
                name,
            )
            .map_err(|(offset, dynamic)| {
                err(
                    path,
                    source,
                    Span::new(
                        source,
                        mapping.get(offset).copied().unwrap_or(f.body.start),
                        mapping.get(offset).copied().unwrap_or(f.body.start) + 1,
                    ),
                    if dynamic { "MINT0722" } else { "MINT0720" },
                    "unsupported reactive System assignment",
                    "use separate named field assignments",
                )
            })?;
            if let Some(alias) = alias {
                let alias_inserts = crate::body::reactive::instrument_for_root(
                    body,
                    &reactive,
                    &enum_reactive,
                    debug,
                    alias,
                )
                .map_err(|(offset, dynamic)| {
                    err(
                        path,
                        source,
                        Span::new(
                            source,
                            mapping.get(offset).copied().unwrap_or(f.body.start),
                            mapping.get(offset).copied().unwrap_or(f.body.start) + 1,
                        ),
                        if dynamic { "MINT0722" } else { "MINT0720" },
                        "unsupported reactive System assignment",
                        "use separate named field assignments",
                    )
                })?;
                inserts.extend(alias_inserts);
            }
            if let Some((replicated, _)) = replication {
                let names = replicated
                    .fields
                    .iter()
                    .map(|field| field.name.clone())
                    .collect::<Vec<_>>();
                let mut roots = vec![name.as_str()];
                if let Some(alias) = alias {
                    roots.push(alias);
                }
                let (marks, misuse) =
                    crate::body::replication::explicit_marks_for_roots(body, &names, &roots);
                if let Some(offset) = misuse {
                    let at = mapping.get(offset).copied().unwrap_or(f.body.start);
                    return Err(err(
                        path,
                        source,
                        Span::new(source, at, at + 1),
                        "MINT1208",
                        "`replicate(...)` takes one replicated field of this System",
                        "write `replicate(items)` for a replicated field",
                    ));
                }
                for (field, start, end) in marks {
                    let bit = replicated
                        .fields
                        .iter()
                        .find(|known| known.name == field)
                        .invariant("a replicated write names a field of the replication manifest")
                        .index;
                    inserts.push(crate::body::reactive::Insertion {
                        offset: start,
                        replace_end: Some(end),
                        text: format!("do ({name} :: any).__mint_repmark({name}, {bit}) end"),
                    });
                }
                inserts.extend(system_replication_inserts(
                    body,
                    name,
                    replicated,
                    path,
                    source,
                    &mapping,
                    f.body.start,
                )?);
                if let Some(alias) = alias {
                    inserts.extend(system_replication_inserts(
                        body,
                        alias,
                        replicated,
                        path,
                        source,
                        &mapping,
                        f.body.start,
                    )?);
                }
            }
            let source_locals = file_locals_before(class, source, f.header.start);
            for system in reactive_systems {
                if f.params
                    .iter()
                    .any(|parameter| parameter.name == system.name)
                    || source_locals.iter().any(|local| local == system.name)
                    || fields
                        .iter()
                        .chain(&methods)
                        .chain(&private)
                        .any(|member| member == system.name)
                {
                    continue;
                }
                let extra = crate::body::reactive::instrument_for_root(
                    body,
                    &system.fields,
                    &system.enum_fields,
                    debug,
                    system.name,
                )
                .map_err(|(offset, dynamic)| {
                    err(
                        path,
                        source,
                        Span::new(
                            source,
                            mapping.get(offset).copied().unwrap_or(f.body.start),
                            mapping.get(offset).copied().unwrap_or(f.body.start) + 1,
                        ),
                        if dynamic { "MINT0722" } else { "MINT0720" },
                        "unsupported reactive System assignment",
                        "use separate named field assignments",
                    )
                })?;
                inserts.extend(extra);
                if let Some(replicated) = system.replicated {
                    inserts.extend(system_replication_inserts(
                        body,
                        system.name,
                        replicated,
                        path,
                        source,
                        &mapping,
                        f.body.start,
                    )?);
                }
            }
            sort_instrumentation(&mut inserts);
            let mut body_text = body.to_owned();
            for insertion in inserts.iter().rev() {
                let mapped = mapping.get(insertion.offset).copied().unwrap_or(f.body.end);
                let end = insertion.replace_end.unwrap_or(insertion.offset);
                body_text.replace_range(insertion.offset..end, &insertion.text);
                mapping.splice(
                    insertion.offset..end,
                    std::iter::repeat_n(mapped, insertion.text.len()),
                );
            }
            edits.push(Edit {
                start: f.body.start,
                end: f.body.end,
                text: body_text,
                mapping: Some(mapping),
            });
            let target = if f.handler {
                let handler = format!("__mint_handler_{handler_index}");
                let event_name = f.name.as_str();
                match crate::schedule::event_kind(event_name) {
                    Some(crate::schedule::EventKind::Phase) => {
                        lifecycle_handlers.push((event_name.to_owned(), handler.clone()))
                    }
                    Some(crate::schedule::EventKind::RunService) => {
                        scheduled_handlers.push((event_name.to_owned(), handler.clone()))
                    }
                    None => {
                        let base =
                            f.header.start + source[f.header.clone()].find(&f.name).unwrap_or(0);
                        let target_line = Span::new(source, base, base).line;
                        let event = resolve_expression(
                            path,
                            source,
                            base,
                            target_line,
                            &f.name,
                            &function_context,
                        )?;
                        let reactive_field = reactive
                            .iter()
                            .find(|field| reactive_signal_name(field) == f.name);
                        let callback = if let Some(field) = reactive_field {
                            format!(
                                "{name}.__reactive_{field} = true; local __ok, __error = pcall({name}.{handler}, ...); {name}.__reactive_{field} = nil; if not __ok then error(__error, 0) end"
                            )
                        } else {
                            format!("{name}.{handler}(...)")
                        };
                        connections.push(format!(
                            "{name}.maid:Connect(({event} :: any), function(...) {callback} end)"
                        ));
                    }
                }
                format!("{name}.{handler}")
            } else if f.kind == MethodKind::Private {
                f.name.clone()
            } else {
                format!("{name}.{}", f.name)
            };
            if !source[f.header.clone()].contains('\n') {
                let returns = f
                    .returns
                    .as_ref()
                    .map(|s| format!(": {s}"))
                    .unwrap_or_default();
                let mut defaults = String::new();
                let mut search_offset = 0;
                for (i, parameter) in f.params.iter().enumerate() {
                    if let Some(value) = &parameter.default {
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
                        let resolved = resolve_expression(
                            path,
                            source,
                            base,
                            def_line,
                            raw_val,
                            &function_context,
                        )?;
                        let arg = argument_name(&effective_params, i);
                        let ty = effective_params[i].type_name.as_deref().unwrap_or("any");
                        defaults.push_str(&format!(
                        " if {arg} == nil then {arg} = {resolved} end; local {}: {ty} = {arg} :: {ty}",
                        parameter.name
                    ));
                    }
                }
                edits.push(Edit {
                    start: f.header.start,
                    end: f.header.end,
                    text: format!(
                        "function {target}({}){returns}{defaults}",
                        signature_decl(&effective_params)
                    ),
                    mapping: None,
                });
            } else {
                let (edit, fn_epi) = super::build_multiline_fn_header(
                    source,
                    handler_index,
                    f,
                    &effective_params,
                    &target,
                    None,
                    "",
                    |raw, base, def_line| {
                        resolve_expression(path, source, base, def_line, raw, &function_context)
                    },
                )?;
                edits.push(edit);
                if !f.handler {
                    if let Some(chk) = &fn_epi.epilogue_check {
                        epilogue_checks.push_str(&format!("\n{}", chk.trim_end()));
                    }
                    fn_epilogues.insert(f.name.clone(), fn_epi);
                }
            }
            Ok(())
        })();
        if let Err(e) = outcome {
            system_errors.extend(e);
        }
    }
    let class_names = imports
        .iter()
        .map(|import| import.name)
        .chain(std::iter::once(name.as_str()))
        .collect::<Vec<_>>();
    let mut members = Vec::new();
    for (field, decl) in schema
        .fields
        .iter()
        .zip(&class.fields)
        .filter(|(field, _)| !field.private)
    {
        let ty = field_type_overrides
            .get(&field.name)
            .cloned()
            .or_else(|| field.type_name.clone())
            .or_else(|| field.inferred_type.clone())
            .or_else(|| {
                decl.initializer.as_deref().and_then(|value| {
                    crate::codegen::infer_type_with_enums(
                        value,
                        &class_names,
                        &file_type_aliases(class, source),
                        enums,
                    )
                })
            });
        match ty {
            Some(ty) => members.push(format!("{}: {ty}", field.name)),
            None => system_errors.extend(err(
                path,
                source,
                Span::new(source, decl.range.start, decl.range.end),
                "MINT0401",
                format!("cannot infer type of '{}'", field.name),
                "write an explicit type annotation",
            )),
        }
    }
    system_errors.finish()?;
    edits.sort_by_key(|edit| edit.start);
    if edits.windows(2).any(|w| w[0].end > w[1].start) {
        return Err(err(
            path,
            source,
            Span::new(source, 0, 0),
            "MINT0101",
            "overlapping System edits",
            "report this compiler bug",
        ));
    }
    let mut out = source.to_owned();
    let mut mapping = (0..source.len()).collect::<Vec<_>>();
    for edit in edits.iter().rev() {
        if source[edit.start..edit.end].matches('\n').count() != edit.text.matches('\n').count() {
            return Err(err(
                path,
                source,
                Span::new(source, edit.start, edit.end),
                "MINT0101",
                "System edit changed line count",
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
    let mut insert = 0;
    for line in out.split_inclusive('\n') {
        if line.trim_start().starts_with("--!") {
            insert += line.len()
        } else {
            break;
        }
    }
    let forwards = private
        .iter()
        .map(|p| format!("local {p} = nil :: any; "))
        .collect::<String>();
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
    let service_prologue = services
        .iter()
        .map(|service| format!("local {service} = game:GetService(\"{service}\"); "))
        .collect::<String>();
    let package_prologue = packages
        .iter()
        .map(|package| format!("local {} = {}; ", package.name, package.require))
        .collect::<String>();
    let signal_prologue = signal_require
        .map(|require| format!("local __mint_Signal = {require}; "))
        .unwrap_or_default();
    let signal_init = schema
        .signals
        .iter()
        .map(|signal| format!("{name}.{} = __mint_Signal.new(); ", signal.name))
        .collect::<String>();
    let maid_prologue = maid_require
        .map(|require| format!("local __mint_Maid = {require}; "))
        .unwrap_or_default();
    let maid_init = if schema.uses_maid {
        format!("{name}.maid = __mint_Maid.new(); ")
    } else {
        String::new()
    };
    let alias_prologue = alias
        .map(|alias| format!("local {alias} = {name}; "))
        .unwrap_or_default();
    let replication_prologue = replication.map(|(replicated, require)| {
        let fields = replicated.fields.iter().map(|field| format!("{:?}", field.name)).collect::<Vec<_>>().join(", ");
        let debug_setup = if debug { "__mint_Rep.setDebug(true); " } else { "" };
        format!("local __mint_Rep = {require}; {debug_setup}__mint_Rep.describe({}, {:?}, {{ {fields} }}, {}); {name}.__repId = {}; {name}.__mint_repmark = __mint_Rep.mark({name}); ", replicated.id, replicated.qualified_name, replicated.rate, replicated.id)
    }).unwrap_or_default();
    let prologue = format!(
        "{service_prologue}{package_prologue}{import_prologue}{signal_prologue}{maid_prologue}local {name} = {{}} :: any; {alias_prologue}{signal_init}{maid_init}{forwards}{replication_prologue}"
    );
    out.insert_str(insert, &prologue);
    mapping.splice(insert..insert, std::iter::repeat_n(insert, prologue.len()));
    let init_target = if methods.iter().any(|method| method == "_init") {
        Some(format!("{name}._init"))
    } else if private.iter().any(|method| method == "_init") {
        Some("_init".to_owned())
    } else {
        None
    };
    // `_init` is synchronous even when a callback accidentally yields. Close the
    // coroutine before raising so it cannot later resume after a failed require.
    let init = init_target.map(|target| format!(
        "\ndo local __mint_init = coroutine.create({target}); local __mint_ok, __mint_error = coroutine.resume(__mint_init); if not __mint_ok then error(__mint_error, 0) end; if coroutine.status(__mint_init) ~= \"dead\" then coroutine.close(__mint_init); error(\"System {name}._init must not yield\", 0) end end"
    )).unwrap_or_default();
    for (sig_idx, signal) in schema.signals.iter().enumerate() {
        let types = signal_type_strings
            .get(sig_idx)
            .map(String::as_str)
            .unwrap_or("");
        members.push(format!("{}: __mint_Signal.Signal<{types}>", signal.name));
    }
    for method in schema
        .methods
        .iter()
        .filter(|method| method.kind != MethodKind::Private)
    {
        if let Some(epi) = fn_epilogues.get(&method.name) {
            members.push(epi.format_method(&method.name, None));
        } else {
            members.push(format!(
                "{}: ({}) -> {}",
                method.name,
                param_decl(&method.params),
                method.returns.as_deref().unwrap_or("()")
            ));
        }
    }
    let public = members.join(", ");
    let cleanup = if schema.uses_maid {
        format!("\nfunction {name}.__mint_cleanup() {name}.maid:Destroy() end")
    } else {
        String::new()
    };
    // Expose compiler-only lifecycle entry points outside the typed public facade.
    // Bootstrap invokes ready before this System's Startup handlers; independent
    // Systems are run concurrently by Mint.runSystemLayers.
    let ready_target = if methods.iter().any(|method| method == "_ready") {
        Some(format!("{name}._ready"))
    } else if private.iter().any(|method| method == "_ready") {
        Some("_ready".to_owned())
    } else {
        None
    };
    let mut lifecycle = String::new();
    for phase in ["PreStartup", "Startup", "PostStartup", "Shutdown"] {
        let mut calls = Vec::new();
        if phase == "Startup"
            && let Some(target) = &ready_target
        {
            calls.push(format!("{target}()"));
        }
        calls.extend(
            lifecycle_handlers
                .iter()
                .filter(|(event, _)| event == phase)
                .map(|(_, handler)| format!("{name}.{handler}()")),
        );
        if phase == "Shutdown" && schema.uses_maid {
            let body = calls.join("; ");
            calls = vec![format!(
                "local __mint_ok, __mint_error = pcall(function() {body} end); {name}.__mint_cleanup(); if not __mint_ok then error(__mint_error, 0) end"
            )];
        }
        if !calls.is_empty() {
            lifecycle.push_str(&format!(
                "\nfunction {name}.__mint_phase_{phase}() {} end",
                calls.join("; ")
            ));
        }
    }
    if !scheduled_handlers.is_empty() {
        lifecycle.push_str(&format!(
            "\n{name}.__mint_static_handlers = {{ {} }}",
            scheduled_handlers
                .iter()
                .map(|(event, handler)| format!(
                    "{{ event = \"{event}\", run = {name}.{handler} }}"
                ))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    let connections = connections
        .into_iter()
        .map(|connection| format!("\n{connection}"))
        .collect::<String>();
    let alias_type = alias
        .map(|alias| format!("\nexport type {alias} = {name}"))
        .unwrap_or_default();
    let registration = replication
        .map(|(replicated, _)| format!("\n__mint_Rep.registerSingleton({}, {name})", replicated.id))
        .unwrap_or_default();
    let end = format!(
        "\nexport type {name} = {{ {public} }}{alias_type}{cleanup}{lifecycle}{connections}{registration}{init}{epilogue_checks}\nreturn {name} :: {name}\n"
    );
    out.push_str(&end);
    mapping.extend(std::iter::repeat_n(source.len(), end.len()));
    Ok((out, mapping))
}

/// Returns `Some(alias)` when a `luau-lsp` diagnostic is the narrow
/// `Luau.LocalUnused` translation artefact on the compiler-emitted
/// `local <alias> = <file_stem>; ` prologue of an `extends System` file whose
/// `className` differs from its file stem (Round 15 M0 Observation 4 / M3).
pub fn filtered_alias_unused_artefact<'a>(
    file_stem: &str,
    generated_text: &str,
    luau_line: usize,
    luau_column: usize,
    code: &str,
    message: &'a str,
) -> Option<&'a str> {
    if code != "Luau.LocalUnused" {
        return None;
    }
    let alias = message
        .strip_prefix("Variable '")?
        .strip_suffix("' is never used; prefix with '_' to silence")?;
    if alias.is_empty() || alias == file_stem {
        return None;
    }
    let prologue_line = 1 + generated_text
        .lines()
        .take_while(|line| line.trim_start().starts_with("--!"))
        .count();
    if luau_line != prologue_line {
        return None;
    }
    let gen_line = generated_text.lines().nth(prologue_line - 1)?;
    let prefix = format!("local {file_stem} = {{}} :: any; local ");
    let needle = format!("{prefix}{alias} = {file_stem}; ");
    let at = gen_line.find(&needle)?;
    let expected_column = gen_line[..at].chars().count() + prefix.chars().count() + 1;
    (luau_column == expected_column).then_some(alias)
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
fn emit_basic(
    path: &Path,
    source: &str,
    class: &ParsedClass,
    imports: &[Import<'_>],
    inferred_services: &[&str],
    signal_require: Option<&str>,
    maid_require: Option<&str>,
    reactive_systems: &[ReactiveSystem<'_>],
    enums: &[(String, Vec<String>)],
    debug: bool,
    replication: Option<(&crate::replication::ReplicatedClass, &str)>,
) -> Result<(String, Vec<usize>)> {
    emit_basic_with_types(
        path,
        source,
        class,
        imports,
        inferred_services,
        &[],
        signal_require,
        maid_require,
        reactive_systems,
        enums,
        debug,
        replication,
        &[],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn basic_system_emission_rewrites_bare_members_and_preserves_mapping() {
        let source = "--!strict\nextends System\nvar count: number = 1\nprivate func Bump()\n    count += 1\nend\nfunc Add(value: number)\n    Bump()\n    count += value\nend\nfunc _init()\n    Add(2)\nend\n";
        let path = Path::new("Score.mint");
        let class = parse_class(path, source, Some(Side::Shared)).unwrap();
        let (output, offsets) = emit_basic(
            path,
            source,
            &class,
            &[],
            &[],
            None,
            None,
            &[],
            &[],
            false,
            None,
        )
        .unwrap();
        for fragment in [
            "Score.count = 1",
            "function Bump()",
            "Score.count += 1",
            "function Score.Add(value: number)",
            "Bump()",
            "Score.count += value",
            "Score.Add(2)",
            "coroutine.create(Score._init)",
            "coroutine.close(__mint_init)",
            "System Score._init must not yield",
            "export type Score = { count: number, Add: (value: number) -> (), _init: () -> () }",
            "return Score :: Score",
        ] {
            assert!(output.contains(fragment), "{fragment}: {output}");
        }
        assert!(!output.contains("self"));
        assert!(!output.contains("Score.new"));
        assert_eq!(offsets.len(), output.len());
        let at = output.find("count += value").unwrap();
        assert_eq!(&source[offsets[at]..offsets[at] + 5], "count");
        assert!(full_moon::parse(&output).is_ok(), "{output}");
    }
    #[test]
    fn basic_system_imports_services_and_hides_private_members_in_facade() {
        let source = "extends System\nservice Players\nvar count: number = 0\nprivate var secret: number = 4\nfunc Go()\n    print(Players, Other, count)\nend\nprivate func Hide()\nend\n";
        let path = Path::new("Score.mint");
        let class = parse_class(path, source, Some(Side::Shared)).unwrap();
        let imports = [Import {
            name: "Other",
            require: "require(script.Parent.Other)",
            facade: false,
            replica: false,
        }];
        let (output, offsets) = emit_basic(
            path,
            source,
            &class,
            &imports,
            &["Workspace"],
            None,
            None,
            &[],
            &[],
            false,
            None,
        )
        .unwrap();
        assert!(output.contains("local Players = game:GetService(\"Players\")"));
        assert!(output.contains("local Workspace = game:GetService(\"Workspace\")"));
        assert!(
            output.contains("local Other = require(script.Parent.Other); type Other = Other.Other")
        );
        let facade = output
            .lines()
            .find(|line| line.starts_with("export type Score ="))
            .unwrap();
        assert!(facade.contains("count: number"));
        assert!(facade.contains("Go: () -> ()"));
        assert!(!facade.contains("secret") && !facade.contains("Hide"));
        assert_eq!(offsets.len(), output.len());
        assert!(full_moon::parse(&output).is_ok(), "{output}");
    }
    #[test]
    fn system_handler_parameters_infer_signal_and_event_types() {
        let source = "extends System\nsignal Ping(value: string)\non Ping(value)\n    print(value)\nend\non Heartbeat(dt)\n    print(dt)\nend\n";
        let path = Path::new("Score.mint");
        let class = parse_class(path, source, Some(Side::Shared)).unwrap();
        let (output, _) = emit_basic(
            path,
            source,
            &class,
            &[],
            &[],
            Some("__mockSignal"),
            Some("__mockMaid"),
            &[],
            &[],
            false,
            None,
        )
        .unwrap();
        assert!(
            output.contains("function Score.__mint_handler_0(value: string)"),
            "{output}"
        );
        assert!(
            output.contains("function Score.__mint_handler_1(dt: number)"),
            "{output}"
        );
    }
    #[test]
    fn system_match_checks_visible_enum_exhaustiveness() {
        let source = "extends System\nfunc Go(value: any)\n    match value\n    case Phase.Idle\n        print(value)\n    end\nend\n";
        let path = Path::new("Score.mint");
        let class = parse_class(path, source, Some(Side::Shared)).unwrap();
        let imports = [Import {
            name: "Phase",
            require: "Phase",
            facade: false,
            replica: false,
        }];
        let enums = [(
            "Phase".to_owned(),
            vec!["Idle".to_owned(), "Live".to_owned()],
        )];
        let error = emit_basic(
            path,
            source,
            &class,
            &imports,
            &[],
            None,
            None,
            &[],
            &enums,
            false,
            None,
        )
        .unwrap_err();
        assert_eq!(
            (
                error.0[0].code,
                error.0[0].span.line,
                error.0[0].span.column
            ),
            ("MINT0810", 3, 5)
        );
        let shadow = source.replace("value: any", "value: any, Phase: any");
        let class = parse_class(path, &shadow, Some(Side::Shared)).unwrap();
        assert!(
            emit_basic(
                path,
                &shadow,
                &class,
                &imports,
                &[],
                None,
                None,
                &[],
                &enums,
                false,
                None
            )
            .is_ok()
        );
    }
    #[test]
    fn system_class_name_alias_is_exported_and_writes_are_instrumented() {
        let path = Path::new("Internal.mint");
        let source = "extends System\nclassName Score\nreactive var hp: number = 0\nfunc Go()\n    Score.hp += 1\nend\n";
        let class = parse_class(path, source, Some(Side::Shared)).unwrap();
        let (output, _) = emit_basic(
            path,
            source,
            &class,
            &[],
            &[],
            Some("Signal"),
            None,
            &[],
            &[],
            false,
            None,
        )
        .unwrap();
        assert!(output.contains("local Score = Internal;"));
        assert!(output.contains("Score.HpChanged:Fire"));
        assert!(output.contains("export type Score = Internal"));
        assert!(full_moon::parse(&output).is_ok());
    }
    #[test]
    fn system_reactive_type_validation_and_enum_cast() {
        let path = Path::new("Score.mint");
        let bad = "extends System\nreactive var values: {number} = {}\n";
        let class = parse_class(path, bad, Some(Side::Shared)).unwrap();
        let error = emit_basic(
            path,
            bad,
            &class,
            &[],
            &[],
            Some("Signal"),
            None,
            &[],
            &[],
            false,
            None,
        )
        .unwrap_err();
        assert_eq!(
            (
                error.0[0].code,
                error.0[0].span.line,
                error.0[0].span.column
            ),
            ("MINT0721", 2, 1)
        );
        let source = "extends System\nreactive var phase: Phase = \"Idle\"\nfunc Go()\n    phase = \"Live\"\nend\n";
        let class = parse_class(path, source, Some(Side::Shared)).unwrap();
        let enums = [(
            "Phase".to_owned(),
            vec!["Idle".to_owned(), "Live".to_owned()],
        )];
        let (output, _) = emit_basic(
            path,
            source,
            &class,
            &[],
            &[],
            Some("Signal"),
            None,
            &[],
            &enums,
            false,
            None,
        )
        .unwrap();
        assert!(output.contains("__mint_old :: Phase"), "{output}");
    }
    #[test]
    fn system_reserves_generated_member_names() {
        for source in [
            "extends System\nvar __mint_handler_1: number = 1\n",
            "extends System\nfunc __mint_cleanup()\nend\n",
            "extends System\nsignal __mint_handler_1()\n",
            "extends System\nlocal __mint_Signal = 1\n",
        ] {
            let path = Path::new("Score.mint");
            let class = parse_class(path, source, Some(Side::Shared)).unwrap();
            let error = emit_basic(
                path,
                source,
                &class,
                &[],
                &[],
                Some("Signal"),
                None,
                &[],
                &[],
                false,
                None,
            )
            .unwrap_err();
            assert!(matches!(error.0[0].code, "MINT0101" | "MINT0311"));
            assert_eq!(error.0[0].span.line, 2);
        }
    }
    #[test]
    fn system_generated_bindings_cannot_be_shadowed() {
        for (source, line, column) in [
            (
                "extends System\nvar count: number = 0\nfunc Add(Score: any)\n    count += 1\nend\n",
                3,
                10,
            ),
            (
                "extends System\nprivate func Bump()\nend\nfunc Add()\n    local Bump = 2\nend\n",
                5,
                11,
            ),
        ] {
            let path = Path::new("Score.mint");
            let class = parse_class(path, source, Some(Side::Shared)).unwrap();
            let errors = emit_basic(
                path,
                source,
                &class,
                &[],
                &[],
                None,
                None,
                &[],
                &[],
                false,
                None,
            )
            .unwrap_err();
            assert_eq!(errors.0[0].code, "MINT0311");
            assert_eq!(
                (errors.0[0].span.line, errors.0[0].span.column),
                (line, column)
            );
        }
    }
    #[test]
    fn system_passthrough_helper_cannot_capture_bare_member() {
        let source = "extends System\nvar count: number = 1\nlocal function helper()\n    return count\nend\n";
        let path = Path::new("Score.mint");
        let class = parse_class(path, source, Some(Side::Shared)).unwrap();
        let error = emit_basic(
            path,
            source,
            &class,
            &[],
            &[],
            None,
            None,
            &[],
            &[],
            false,
            None,
        )
        .unwrap_err();
        assert_eq!(error.0[0].code, "MINT0310");
        assert_eq!((error.0[0].span.line, error.0[0].span.column), (4, 12));
    }
    #[test]
    fn basic_system_emit_runtime_fixtures() {
        let Ok(dir) = std::env::var("MINT_SYSTEM_EMIT_FIXTURES") else {
            return;
        };
        for (name, source) in [
            (
                "good",
                "extends System\nvar count: number = 1\nfunc _init()\n    count += 1\nend\n",
            ),
            (
                "error",
                "extends System\nfunc _init()\n    error(\"expected init failure\")\nend\n",
            ),
            (
                "yield",
                "extends System\nfunc _init()\n    coroutine.yield()\nend\n",
            ),
            (
                "defaults",
                "extends System\nlocal seed = 3\nvar count: number = seed\nfunc Add(value: number = seed)\n    count += value\nend\n",
            ),
            (
                "cross",
                "extends System\nfunc Touch(value: number)\n    Other.hp += value\nend\nfunc Shadow(Other: any)\n    Other.hp += 1\nend\n",
            ),
            (
                "handlers",
                "extends System\nreactive var count: number = 1\nvar handled: number = 0\non CountChanged(new: number, old: number)\n    handled += 1\n    if new == 9 then\n        error(\"expected handler failure\")\n    end\n    if new == 4 then\n        count = 5\n    end\nend\nfunc Add(value: number)\n    count += value\nend\n",
            ),
            (
                "shutdown_cleanup",
                "@server\nextends System\nsignal Ping()\nvar handled: number = 0\non Ping()\n    handled += 1\nend\non Shutdown()\n    error(\"shutdown failed\")\nend\n",
            ),
            (
                "lifecycle",
                "@server\nextends System\nvar state: number = 0\nprivate func _ready()\n    state += 1\nend\non Startup()\n    state *= 10\nend\non Heartbeat(deltaTime: number)\n    state += deltaTime\nend\non Shutdown()\n    state += 2\nend\n",
            ),
            (
                "reactive",
                "extends System\nreactive var count: number = 1\nsignal Ping(value: number)\nfunc Add(value: number)\n    count += value\nend\nfunc PingNow(value: number)\n    Ping:Fire(value)\nend\n",
            ),
        ] {
            let path = Path::new("Score.mint");
            let class = parse_class(path, source, Some(Side::Shared)).unwrap();
            let imports = [Import {
                name: "Other",
                require: "__other",
                facade: false,
                replica: false,
            }];
            let systems = [ReactiveSystem {
                name: "Other",
                fields: vec!["hp".into()],
                enum_fields: vec![],
                replicated: None,
            }];
            let (output, _) = emit_basic(
                path,
                source,
                &class,
                if name == "cross" { &imports } else { &[] },
                &[],
                if name == "reactive" || name == "handlers" || name == "shutdown_cleanup" {
                    Some("__mockSignal")
                } else {
                    None
                },
                if name == "handlers" || name == "shutdown_cleanup" {
                    Some("__mockMaid")
                } else {
                    None
                },
                if name == "cross" { &systems } else { &[] },
                &[],
                false,
                None,
            )
            .unwrap();
            std::fs::write(Path::new(&dir).join(format!("{name}.luau")), output).unwrap();
        }
    }
}
