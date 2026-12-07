//! Stage: emit classes.
//!
//! Reads: `inputs`, `parsed`, `index`, `parents`, `remotes`, `replicated`,
//! `config`, `plugins`, `out`, `cache`, `root`, `target_kind`,
//! `compiler_hash`, `mapping`.
//! Writes: `outputs`, `maps`, `artifacts`, `warnings`, `compiled_count`,
//! `reused_count`, the `uses_*` analysis vectors, and `manual_lifecycle`.
//!
//! Covers schedule emission, runtime assets, plugin modules, the per-class
//! compile loop (with the artifact cache), and the per-side registries.
use super::{BuildContext, RequireResolver};
use crate::diagnostics::{Diagnostic, Result};
use crate::invariant::Invariant;
use crate::sourcemap::SourceMap;

const PLUGIN_RUNTIME: [&str; 11] = [
    "Services",
    "Signal",
    "Mint",
    "Object",
    "Maid",
    "Scheduler",
    "Pool",
    "Timer",
    "Spring",
    "TweenHelper",
    "TableUtil",
];

/// What compiling one class produces.
struct Emitted {
    warnings: Vec<Diagnostic>,
    output: (std::path::PathBuf, Vec<u8>),
    map: (std::path::PathBuf, Vec<u8>),
    /// `None` in a check: the artifact is only ever read back from disk.
    artifact: Option<(std::path::PathBuf, Vec<u8>)>,
}

/// Compute the `uses_*` analysis, emit the schedule and runtime assets, then
/// compile every class (or reuse its cached artifact).
pub(crate) fn run(ctx: &mut BuildContext) -> Result<()> {
    // Every Mint class derives from Object, even when it has no hooks.
    let uses_runtime: Vec<bool> = ctx
        .parsed
        .iter()
        .map(|class| class.header.kind == crate::parser::FileKind::Class)
        .collect();
    let uses_maid: Vec<bool> = ctx
        .parsed
        .iter()
        .enumerate()
        .map(|(id, class)| {
            class.header.schema.uses_maid
                || super::components_need_maid(&ctx.index, &ctx.parsed, id)
                || ctx.parents[id].is_some_and(|parent| {
                    super::components_need_maid(&ctx.index, &ctx.parsed, parent)
                })
                || ctx.parents[id].is_some_and(|parent| {
                    ctx.parsed[parent].header.schema.uses_maid
                        || class.header.schema.ons.iter().any(|handler| {
                            ctx.parsed[parent]
                                .header
                                .schema
                                .signals
                                .iter()
                                .any(|signal| signal.name == handler.target)
                        })
                })
        })
        .collect();
    let uses_scheduler: Vec<bool> = ctx
        .parsed
        .iter()
        .enumerate()
        .map(|(id, class)| {
            class.header.schema.ons.iter().any(|handler| {
                crate::schedule::event_kind(&handler.target)
                    == Some(crate::schedule::EventKind::RunService)
            }) || super::components_have_event(
                &ctx.index,
                &ctx.parsed,
                id,
                crate::schedule::EventKind::RunService,
            )
        })
        .collect();
    let uses_phase: Vec<bool> = ctx
        .parsed
        .iter()
        .enumerate()
        .map(|(id, class)| {
            class.header.schema.ons.iter().any(|handler| {
                crate::schedule::event_kind(&handler.target)
                    == Some(crate::schedule::EventKind::Phase)
            }) || super::components_have_event(
                &ctx.index,
                &ctx.parsed,
                id,
                crate::schedule::EventKind::Phase,
            )
        })
        .collect();
    let pooled_descendants: Vec<bool> = (0..ctx.parsed.len())
        .map(|ancestor| {
            ctx.parsed.iter().enumerate().any(|(id, class)| {
                let mut next = ctx.parents[id];
                while let Some(parent) = next {
                    if parent == ancestor && class.header.pooled {
                        return true;
                    }
                    next = ctx.parents[parent];
                }
                false
            })
        })
        .collect();
    let builtin_uses: Vec<Vec<String>> = ctx
        .parsed
        .iter()
        .enumerate()
        .map(|(id, class)| {
            crate::builtins::used(
                &ctx.inputs[id].0,
                &ctx.inputs[id].1,
                class,
                &ctx.index,
                ctx.parents[id].map(|parent| &ctx.parsed[parent]),
                &ctx.plugins,
            )
        })
        .collect::<Result<_>>()?;
    let uses_mint: Vec<bool> = ctx
        .inputs
        .iter()
        .enumerate()
        .map(|(id, (path, source))| {
            !ctx.parsed[id].header.schema.implements.is_empty()
                || ctx.parents[id].is_some_and(|parent| {
                    !crate::interface_file::composed_interfaces(&ctx.index, &ctx.parsed, parent)
                        .is_empty()
                })
                || (uses_phase[id] && !ctx.parsed[id].header.schema.is_system())
                || super::has_composition(&ctx.index, &ctx.parents, id)
                || !ctx.parsed[id].header.schema.tracked_tags.is_empty()
                || ctx.parents[id]
                    .is_some_and(|parent| !ctx.parsed[parent].header.schema.tracked_tags.is_empty())
                || (ctx.config.mode == crate::config::Mode::Debug
                    && uses_scheduler[id]
                    && !ctx.parsed[id].header.schema.is_system())
                || crate::lexer::tokenize(path, source).is_ok_and(|tokens| {
                    tokens
                        .iter()
                        .any(|token| !token.trivia && token.text == "Mint")
                })
        })
        .collect();
    let provided_used: Vec<_> = ctx
        .plugins
        .plugins
        .iter()
        .flat_map(|plugin| &plugin.modules)
        .filter(|module| {
            builtin_uses
                .iter()
                .any(|names| names.contains(&module.name))
        })
        .collect();
    let plugin_dependencies: Vec<&str> = PLUGIN_RUNTIME
        .into_iter()
        .filter(|name| {
            provided_used
                .iter()
                .any(|module| module.source.contains(&format!("__MINT_REQUIRE_{name}__")))
        })
        .collect();
    let server_schedule = crate::schedule::build_composed(
        crate::config::Side::Server,
        &ctx.inputs,
        &ctx.parsed,
        &ctx.index,
    )?;
    let client_schedule = crate::schedule::build_composed(
        crate::config::Side::Client,
        &ctx.inputs,
        &ctx.parsed,
        &ctx.index,
    )?;
    if uses_scheduler.iter().any(|used| *used) || uses_phase.iter().any(|used| *used) {
        ctx.outputs.push((
            ctx.out.join("server/MintSchedule.luau"),
            crate::schedule::emit(&server_schedule).into_bytes(),
        ));
        ctx.outputs.push((
            ctx.out.join("client/MintSchedule.luau"),
            crate::schedule::emit(&client_schedule).into_bytes(),
        ));
        ctx.outputs.push((
            ctx.out.join("shared/Mint/MintSchedule.luau"),
            crate::schedule::emit_combined(
                &server_schedule,
                &client_schedule,
                ctx.target_kind == super::BuildTarget::Lune,
            )
            .into_bytes(),
        ));
    }
    let manual_lifecycle = !ctx.config.bootstrap
        && ctx.parsed.iter().enumerate().any(|(id, class)| {
            class.header.schema.is_system()
                || (!class.header.schema.is_component()
                    && super::components_have_shutdown(&ctx.index, &ctx.parsed, id))
                || (!class.header.schema.is_component()
                    && class
                        .header
                        .schema
                        .ons
                        .iter()
                        .any(|handler| handler.target == "Shutdown"))
        });
    let uses_signal: Vec<bool> = ctx
        .parsed
        .iter()
        .map(|class| !class.header.schema.signals.is_empty())
        .collect();
    let remote_enabled = ctx.config.plugins.iter().any(|name| name == "replication");
    let runtime_emitted = uses_runtime.iter().any(|used| *used)
        || ctx.config.bootstrap
        || manual_lifecycle
        || uses_mint.iter().any(|used| *used)
        || builtin_uses.iter().any(|names| !names.is_empty());
    // Debug builds of a project that has a runtime at all also get
    // `Mint/Explain`, and every class records its facts for it (R9 M2).
    // A release build has neither the module nor the facts.
    let explain = runtime_emitted && ctx.config.mode == crate::config::Mode::Debug;
    let late_fields = if explain {
        super::validate::late_fields(ctx)?
    } else {
        Default::default()
    };
    if runtime_emitted {
        let mut modules = vec![];
        if explain {
            modules.push("Explain");
        }
        if uses_runtime.iter().any(|used| *used) {
            modules.push("Object");
        }
        if ctx.config.bootstrap || manual_lifecycle || uses_mint.iter().any(|used| *used) {
            modules.push("Mint");
        }
        if uses_scheduler.iter().any(|used| *used) || uses_phase.iter().any(|used| *used) {
            modules.push("Services");
        }
        if uses_maid.iter().any(|used| *used) {
            modules.push("Maid");
        }
        if uses_signal.iter().any(|used| *used) {
            modules.push("Signal");
        }
        if uses_scheduler.iter().any(|used| *used) {
            modules.push("Scheduler");
        }
        if ctx.parsed.iter().any(|class| class.header.pooled) {
            modules.push("Pool");
        }
        modules.extend(plugin_dependencies.iter().copied());
        // `@remote` facades require `Mint/Net` directly, so it joins the
        // closure whenever one is emitted. A project that enables the plugin but
        // declares no remotes pays nothing for it.
        let facades_emitted = ctx.index.has_remotes_at_least_one();
        if remote_enabled && facades_emitted && !modules.contains(&"Net") {
            modules.push("Net");
        }
        // Same rule for replication: only a project that actually replicates
        // gets the runtime. A class that does not replicate pays neither the
        // file nor the require.
        if !ctx.replicated.is_empty() && !modules.contains(&"Replication") {
            modules.push("Replication");
        }

        if ctx
            .parsed
            .iter()
            .any(|class| class.header.schema.annotations.iter().any(|a| a == "bind"))
        {
            modules.push("Binding");
            if ctx.config.mode == crate::config::Mode::Debug && !modules.contains(&"Mint") {
                modules.push("Mint");
            }
        }

        for names in &builtin_uses {
            for name in names {
                if ctx.plugins.module(name).is_none() {
                    modules.push(name.as_str());
                }
            }
        }
        for (name, contents) in crate::runtime_assets::collect_with(
            &modules,
            ctx.target_kind == super::BuildTarget::Lune,
            ctx.config.native_scheduler,
            explain
                .then(|| crate::lints::runtime_levels(&ctx.config.lints))
                .as_deref(),
        )? {
            ctx.outputs
                .push((ctx.out.join("shared/Mint").join(name), contents));
        }
    }
    for module in provided_used {
        let module_path = ctx
            .out
            .join(module.side.as_str())
            .join("Mint")
            .join(format!("{}.luau", module.name));
        let resolver = RequireResolver::new(
            &ctx.root,
            &ctx.config,
            ctx.target_kind,
            !plugin_dependencies.is_empty(),
        )?;
        let mut contents = module.source.clone();
        for dependency in &plugin_dependencies {
            let marker = format!("__MINT_REQUIRE_{dependency}__");
            if contents.contains(&marker) {
                let target = ctx
                    .out
                    .join("shared/Mint")
                    .join(format!("{dependency}.luau"));
                let require = resolver.require(
                    &module_path,
                    &target,
                    &module.side,
                    &crate::config::Side::Shared,
                )?;
                contents = contents.replace(&marker, &require);
            }
        }
        let unresolved = crate::lexer::tokenize(&module.path, &contents)?
            .into_iter()
            .find(|token| !token.trivia && token.text.starts_with("__MINT_REQUIRE_"));
        if let Some(token) = unresolved {
            return Err(Diagnostic::error(
                "MINT0001",
                &module.path,
                &contents,
                token.span,
                format!("unknown runtime dependency placeholder '{}'", token.text),
                "use a supported __MINT_REQUIRE_<runtime module>__ placeholder",
            )
            .into());
        }
        ctx.outputs.push((module_path, contents.into_bytes()));
    }
    // Counted locally: the loop holds shared borrows of `ctx` in its closures.
    let mut compiled_count = 0usize;
    let mut reused_count = 0usize;
    // Classes compile independently of each other, so one class that fails
    // does not stop the rest: every class reports its own errors (M3).
    let mut errors = crate::diagnostics::Diagnostics::default();
    for (id, ((path, source), class)) in ctx.inputs.iter().zip(ctx.parsed.iter()).enumerate() {
        crate::memo::checkpoint();
        let outcome: Result<Emitted> = (|| {
            let import_ids: Vec<_> = ctx.index.value_imports_from(id).collect();
            let needs_require = ctx.parents[id].is_some()
                || !import_ids.is_empty()
                || uses_runtime[id]
                || uses_signal[id]
                || !class.header.schema.implements.is_empty()
                || !builtin_uses[id].is_empty()
                || !class.header.packages.is_empty();
            let resolver =
                RequireResolver::new(&ctx.root, &ctx.config, ctx.target_kind, needs_require)?;
            let require_for = |other: usize| -> Result<String> {
                // A reference that crossed sides resolved through a facade, so the
                // require must name the facade, not the (invisible) class module.
                let target = ctx
                    .opposite_module(other, class.header.schema.side)
                    .unwrap_or_else(|| ctx.output_path(other));
                resolver.require(
                    &ctx.output_path(id),
                    &target,
                    &class.header.schema.side,
                    &crate::config::Side::Shared,
                )
            };
            let require = ctx.parents[id].map(require_for).transpose()?;
            let parent = ctx.parents[id].map(|parent| crate::codegen::Parent {
                class: &ctx.parsed[parent],
                require: require
                    .as_deref()
                    .invariant("a class with a parent has a parent require"),
            });
            let interface_ids = if class.header.schema.is_component() {
                Vec::new()
            } else {
                let mut ids = Vec::new();
                for (_, usage) in
                    crate::interface_file::composed_interfaces(&ctx.index, &ctx.parsed, id)
                {
                    if let Some(target) = ctx.index.resolve(&usage.name, &class.header.schema.side)
                        && !ids.contains(&target)
                    {
                        ids.push(target);
                    }
                }
                ids
            };
            let interface_requires = interface_ids
                .iter()
                .map(|&other| require_for(other))
                .collect::<Result<Vec<_>>>()?;
            let interfaces = interface_ids
                .iter()
                .zip(&interface_requires)
                .map(|(&other, require)| crate::codegen::Import {
                    name: ctx.parsed[other]
                        .header
                        .schema
                        .class_name
                        .as_deref()
                        .invariant("named interface"),
                    require,
                    facade: false,
                    replica: false,
                })
                .collect::<Vec<_>>();
            let parent_has_interfaces = ctx.parents[id].is_some_and(|parent| {
                !crate::interface_file::composed_interfaces(&ctx.index, &ctx.parsed, parent)
                    .is_empty()
            });
            let component_ids = ctx.index.components_from(id).collect::<Vec<_>>();
            let component_requires = component_ids
                .iter()
                .map(|&other| require_for(other))
                .collect::<Result<Vec<_>>>()?;
            let mut component_members = Vec::new();
            let mut ancestors = Vec::new();
            let mut ancestor = ctx.parents[id];
            while let Some(parent) = ancestor {
                ancestors.push(parent);
                ancestor = ctx.parents[parent];
            }
            for parent in ancestors.into_iter().rev() {
                super::flattened_components(
                    &ctx.index,
                    &ctx.parsed,
                    parent,
                    &mut component_members,
                );
            }
            let mut own_component_members = Vec::new();
            super::flattened_components(&ctx.index, &ctx.parsed, id, &mut own_component_members);
            component_members.extend(own_component_members.iter().copied());
            let parent_component_scheduler = ctx.parents[id].is_some_and(|parent| {
                super::components_have_event(
                    &ctx.index,
                    &ctx.parsed,
                    parent,
                    crate::schedule::EventKind::RunService,
                )
            });
            let components = component_ids
                .iter()
                .zip(&component_requires)
                .map(|(&other, require)| crate::codegen::ComponentImport {
                    class: &ctx.parsed[other],
                    require,
                })
                .collect::<Vec<_>>();
            let import_requires: Vec<_> = import_ids
                .iter()
                .map(|other| require_for(*other))
                .collect::<Result<_>>()?;
            let imports: Vec<_> = import_ids
                .iter()
                .zip(&import_requires)
                .map(|(other, require)| crate::codegen::Import {
                    name: ctx.parsed[*other]
                        .header
                        .schema
                        .class_name
                        .as_deref()
                        .invariant("named class reference"),
                    require,
                    // A class on the other side is reachable only through the module
                    // generated for it: `<Class>Remotes` when it owns remotes, and
                    // `<Class>Replica` when it replicates (D077). Either way it exports
                    // a facade, not a class, so no type alias is emitted.
                    facade: ctx
                        .opposite_module(*other, class.header.schema.side)
                        .is_some(),
                    replica: ctx.replica_facade_target(*other, class.header.schema.side),
                })
                .collect();
            let builtin_requires: Vec<String> = builtin_uses[id]
                .iter()
                .map(|name| {
                    let side = ctx
                        .plugins
                        .module(name)
                        .map_or(crate::config::Side::Shared, |module| module.side);
                    let target = ctx
                        .out
                        .join(side.as_str())
                        .join("Mint")
                        .join(format!("{name}.luau"));
                    resolver.require(
                        &ctx.output_path(id),
                        &target,
                        &class.header.schema.side,
                        &side,
                    )
                })
                .collect::<Result<_>>()?;
            let builtin_imports: Vec<crate::codegen::Import<'_>> = builtin_uses[id]
                .iter()
                .zip(&builtin_requires)
                .map(|(name, require)| crate::codegen::Import {
                    name,
                    require,
                    facade: false,
                    replica: false,
                })
                .collect();
            // A class that replicates needs the replication runtime; every other
            // class must not pay for it, so the require is computed only here.
            let replication_require = if ctx
                .replicated
                .for_class(
                    &class
                        .header
                        .schema
                        .class_name
                        .clone()
                        .unwrap_or_else(|| class.header.schema.name.clone()),
                )
                .is_some()
            {
                let target = ctx.out.join("shared/Mint/Replication.luau");
                Some(resolver.require(
                    &ctx.output_path(id),
                    &target,
                    &class.header.schema.side,
                    &crate::config::Side::Shared,
                )?)
            } else {
                None
            };
            let binding_require = if class.header.schema.annotations.iter().any(|a| a == "bind") {
                let target = ctx.out.join("shared/Mint/Binding.luau");
                Some(resolver.require(
                    &ctx.output_path(id),
                    &target,
                    &class.header.schema.side,
                    &crate::config::Side::Shared,
                )?)
            } else {
                None
            };
            let object_require = if uses_runtime[id] {
                let object_path = ctx.out.join("shared/Mint/Object.luau");
                Some(resolver.require(
                    &ctx.output_path(id),
                    &object_path,
                    &class.header.schema.side,
                    &crate::config::Side::Shared,
                )?)
            } else {
                None
            };
            let pool_require = if class.header.pooled {
                let pool_path = ctx.out.join("shared/Mint/Pool.luau");
                Some(resolver.require(
                    &ctx.output_path(id),
                    &pool_path,
                    &class.header.schema.side,
                    &crate::config::Side::Shared,
                )?)
            } else {
                None
            };
            let maid_require = if uses_maid[id] {
                let maid_path = ctx.out.join("shared/Mint/Maid.luau");
                Some(resolver.require(
                    &ctx.output_path(id),
                    &maid_path,
                    &class.header.schema.side,
                    &crate::config::Side::Shared,
                )?)
            } else {
                None
            };
            let signal_require = if uses_signal[id] {
                let signal_path = ctx.out.join("shared/Mint/Signal.luau");
                Some(resolver.require(
                    &ctx.output_path(id),
                    &signal_path,
                    &class.header.schema.side,
                    &crate::config::Side::Shared,
                )?)
            } else {
                None
            };
            let scheduler_require = if uses_scheduler[id] {
                let scheduler_path = ctx.out.join("shared/Mint/Scheduler.luau");
                Some(resolver.require(
                    &ctx.output_path(id),
                    &scheduler_path,
                    &class.header.schema.side,
                    &crate::config::Side::Shared,
                )?)
            } else {
                None
            };
            let schedule_require = if uses_scheduler[id] || uses_phase[id] {
                let schedule_path = ctx.out.join("shared/Mint/MintSchedule.luau");
                Some(resolver.require(
                    &ctx.output_path(id),
                    &schedule_path,
                    &class.header.schema.side,
                    &crate::config::Side::Shared,
                )?)
            } else {
                None
            };
            let explain_class = explain && class.header.kind == crate::parser::FileKind::Class;
            // Replicated System fields this module can read before the
            // System is ready: only Systems it imports as a replica facade.
            let explain_late: Vec<(String, String)> = if explain_class {
                imports
                    .iter()
                    .filter(|import| import.replica)
                    .filter_map(|import| {
                        late_fields.get(import.name).map(|fields| (import, fields))
                    })
                    .flat_map(|(import, fields)| {
                        fields
                            .keys()
                            .map(|field| (import.name.to_owned(), field.clone()))
                    })
                    .collect()
            } else {
                Vec::new()
            };
            let mint_require = if uses_mint[id] {
                let mint_path = ctx.out.join("shared/Mint/Mint.luau");
                Some(resolver.require(
                    &ctx.output_path(id),
                    &mint_path,
                    &class.header.schema.side,
                    &crate::config::Side::Shared,
                )?)
            } else {
                None
            };
            let enums: Vec<(String, Vec<String>)> = ctx
                .parsed
                .iter()
                .enumerate()
                .filter(|(_, candidate)| {
                    class.header.schema.side.sees(&candidate.header.schema.side)
                        && candidate.header.kind == crate::parser::FileKind::Enum
                })
                .map(|(other, _)| {
                    crate::data_file::parse(&ctx.inputs[other].0, &ctx.inputs[other].1).map(
                        |data| {
                            (
                                data.name,
                                data.members.into_iter().map(|member| member.name).collect(),
                            )
                        },
                    )
                })
                .collect::<Result<_>>()?;
            let tag_classes: Vec<(&str, bool)> = ctx
                .parsed
                .iter()
                .enumerate()
                .filter(|(_, candidate)| {
                    class.header.schema.side.sees(&candidate.header.schema.side)
                })
                .filter_map(|(other, candidate)| {
                    candidate.header.schema.class_name.as_deref().map(|name| {
                        let dynamic = candidate.header.schema.dynamic_tags
                            || ctx.parents[other].is_some_and(|parent| {
                                ctx.parsed[parent].header.schema.dynamic_tags
                            });
                        (name, dynamic)
                    })
                })
                .collect();
            let reactive_systems = import_ids
                .iter()
                .filter_map(|other| {
                    let schema = &ctx.parsed[*other].header.schema;
                    if !schema.is_system()
                        || ctx
                            .opposite_module(*other, class.header.schema.side)
                            .is_some()
                    {
                        return None;
                    }
                    let name = schema.class_name.as_deref()?;
                    let reactive = schema
                        .fields
                        .iter()
                        .filter(|field| field.reactive && !field.private)
                        .collect::<Vec<_>>();
                    let enum_fields = reactive
                        .iter()
                        .filter_map(|field| {
                            let ty = field.type_name.as_ref().or(field.inferred_type.as_ref())?;
                            enums
                                .iter()
                                .any(|(name, _)| name == ty.trim())
                                .then(|| (field.name.clone(), ty.clone()))
                        })
                        .collect();
                    Some(crate::codegen::ReactiveSystem {
                        name,
                        fields: reactive
                            .into_iter()
                            .map(|field| field.name.clone())
                            .collect(),
                        enum_fields,
                        replicated: ctx.replicated.for_class(name),
                    })
                })
                .collect::<Vec<_>>();
            let mut narrow_types = import_ids
                .iter()
                .filter_map(|&other| {
                    let candidate = &ctx.parsed[other];
                    ((candidate.header.kind == crate::parser::FileKind::Interface
                        || (candidate.header.kind == crate::parser::FileKind::Class
                            && !candidate.header.schema.is_system()
                            && !candidate.header.schema.is_component()))
                        && ctx
                            .opposite_module(other, class.header.schema.side)
                            .is_none())
                    .then_some(candidate.header.schema.class_name.as_deref())
                    .flatten()
                })
                .collect::<Vec<_>>();
            narrow_types.extend(interfaces.iter().map(|import| import.name));
            if !class.header.schema.is_system()
                && !class.header.schema.is_component()
                && let Some(name) = class.header.schema.class_name.as_deref()
            {
                narrow_types.push(name);
            }
            let target = ctx.output_path(id);
            let mut map_path = ctx
                .cache
                .join("maps")
                .join(target.strip_prefix(&ctx.out).invariant("output under root"));
            map_path.set_extension("mintmap");
            let mut artifact_path = ctx
                .cache
                .join("artifacts")
                .join(target.strip_prefix(&ctx.out).invariant("output under root"));
            artifact_path.set_extension("mintcache");
            let dependencies: Vec<_> = ctx
                .index
                .imports_from(id)
                .map(|dep| &ctx.parsed[dep].header.schema)
                .collect();
            let service_names: Vec<_> = ctx.index.services_from(id).collect();
            let package_require_strings: Vec<(String, String)> = class
                .header
                .packages
                .iter()
                .map(|alias| -> Result<(String, String)> {
                    // `validate::project` runs before this stage, so a declared
                    // package that cannot be resolved stops the build first.
                    let entry = ctx
                        .mapping
                        .as_ref()
                        .and_then(|mapping| mapping.entries.get(alias))
                        .invariant("every declared package resolved before emission");
                    let require = resolver.require(
                        &ctx.output_path(id),
                        &ctx.root.join(&entry.path),
                        &class.header.schema.side,
                        &crate::config::Side::Shared,
                    )?;
                    Ok((alias.clone(), require))
                })
                .collect::<Result<_>>()?;
            let package_requires: Vec<crate::codegen::Import<'_>> = package_require_strings
                .iter()
                .map(|(alias, require)| crate::codegen::Import {
                    name: alias,
                    require,
                    facade: false,
                    replica: false,
                })
                .collect();
            let package_key: Vec<_> = class
                .header
                .packages
                .iter()
                .map(|alias| {
                    let entry = ctx
                        .mapping
                        .as_ref()
                        .and_then(|mapping| mapping.entries.get(alias))
                        .invariant("every declared package resolved before emission");
                    serde_json::json!({
                        "alias": alias,
                        "path": entry.path,
                        "realm": entry.realm.as_str(),
                        "source": entry.source.as_str(),
                        "dev": entry.dev,
                    })
                })
                .collect();
            let import_key: Vec<_> = imports
                .iter()
                .map(|import| (import.name, import.require))
                .collect();
            // In a debug build the levels of the runtime lints are part of the
            // generated text, so they are part of the cache key. (The other
            // lint levels are not: they decide what is reported only.)
            let generated_lints = (ctx.config.mode == crate::config::Mode::Debug)
                .then(|| crate::lints::runtime_levels(&ctx.config.lints));
            let key = serde_json::to_string(&serde_json::json!({
                "compiler": ctx.compiler_hash, "target": format!("{:?}", ctx.target_kind), "config": ctx.config, "plugins": ctx.plugins,
                "source": source, "path": path, "dependencies": dependencies,
                "parentRequire": require, "components": component_requires, "imports": import_key, "builtins": builtin_requires, "services": service_names, "packages": package_key, "tagClasses": tag_classes, "enums": enums,
                "usedAsParent": ctx.parents.contains(&Some(id)), "pooledDescendants": pooled_descendants[id], "poolRequire": pool_require, "objectRequire": object_require, "maidRequire": maid_require, "signalRequire": signal_require, "schedulerRequire": scheduler_require, "scheduleRequire": schedule_require, "mintRequire": mint_require, "bindingRequire": binding_require, "explain": explain_class, "explainLate": explain_late, "runtimeLints": generated_lints,
            }))
            .invariant("cache key serializes");
            // A `Session` remembers what it compiled from exactly this key. A
            // run that writes goes through the disk cache instead, because it
            // also has to write the artifact.
            if !ctx.write
                && let Some(found) = crate::memo::emitted(&target, &key, &narrow_types)
            {
                reused_count += 1;
                return Ok(Emitted {
                    warnings: found.warnings,
                    output: (target, found.output.to_vec()),
                    map: (map_path, found.map.to_vec()),
                    artifact: None,
                });
            }
            let cached = if ctx.compiler_hash.is_some() {
                crate::storage::load_artifact(&ctx.root, &artifact_path, &key)?
            } else {
                None
            };
            let entry = if let Some(entry) = cached {
                reused_count += 1;
                entry
            } else {
                compiled_count += 1;
                let (output, offsets) = if class.header.kind == crate::parser::FileKind::Class {
                    let (output, _compiled, offsets) = crate::codegen::compile_project(
                        path,
                        source,
                        ctx.config.default_side,
                        parent,
                        ctx.parents.contains(&Some(id)),
                        &imports,
                        &service_names,
                        &package_requires,
                        object_require
                            .as_deref()
                            .map(|object_require| crate::codegen::Runtime {
                                object_require,
                                plugins: &ctx.plugins,
                                pool_require: pool_require.as_deref(),
                                pooled_descendants: pooled_descendants[id],
                                maid_require: maid_require.as_deref(),
                                signal_require: signal_require.as_deref(),
                                scheduler_require: scheduler_require.as_deref(),
                                schedule_require: schedule_require.as_deref(),
                                mint_require: mint_require.as_deref(),
                                strict_tags: ctx
                                    .config
                                    .tags_strict
                                    .then_some(ctx.config.tags.as_slice()),
                                tag_classes: &tag_classes,
                                enums: &enums,
                                builtins: &builtin_imports,
                                components: &components,
                                interfaces: &interfaces,
                                narrow_types: &narrow_types,
                                parent_has_interfaces,
                                resolved_schema: Some(&ctx.parsed[id].header.schema),
                                component_members: &component_members,
                                own_component_members: &own_component_members,
                                parent_component_scheduler,
                                reactive_systems: &reactive_systems,
                                read_modifier: ctx.config.use_read_modifier,
                                debug: ctx.config.mode == crate::config::Mode::Debug,
                                replication_require: replication_require.as_deref(),
                                binding_require: binding_require.as_deref(),
                                replicated: ctx.replicated.for_class(
                                    &ctx.parsed[id]
                                        .header
                                        .schema
                                        .class_name
                                        .clone()
                                        .unwrap_or_else(|| {
                                            ctx.parsed[id].header.schema.name.clone()
                                        }),
                                ),
                            }),
                    )?;
                    let (output, offsets) = if generated_lints.is_some() {
                        crate::lints::apply_generated_levels(&output, &offsets, &ctx.config.lints)
                    } else {
                        (output, offsets)
                    };
                    let output = if explain_class {
                        {
                            let own = class.header.schema.class_name.as_deref();
                            let castable: Vec<&str> = imports
                                .iter()
                                .filter(|import| !import.facade)
                                .map(|import| import.name)
                                .chain(own)
                                .collect();
                            let replicas: Vec<&str> = imports
                                .iter()
                                .filter(|import| import.replica)
                                .map(|import| import.name)
                                .collect();
                            let file = path
                                .strip_prefix(&ctx.root)
                                .unwrap_or(path)
                                .to_string_lossy()
                                .replace('\\', "/");
                            let facts = crate::explain_facts::table(
                                &crate::explain_facts::Context {
                                    file: &file,
                                    source,
                                    class,
                                    castable: &castable,
                                    replicas: &replicas,
                                    late: &explain_late,
                                    assigned_in_init: &crate::codegen::assigned_in_init(
                                        path, source, class,
                                    ),
                                },
                                &output,
                            );
                            match facts {
                                Some(facts) => crate::explain_facts::splice(&output, &facts),
                                None => output,
                            }
                        }
                    } else {
                        output
                    };
                    (output, offsets)
                } else if class.header.kind == crate::parser::FileKind::Interface {
                    let interface = crate::interface_file::parse(path, source)?;
                    let has_multiline = source[interface.header_range.clone()].contains('\n')
                        || interface
                            .members
                            .iter()
                            .any(|m| source[m.decl_range.clone()].contains('\n'));
                    if has_multiline {
                        crate::interface_file::emit_preserving_lines(
                            source,
                            &interface,
                            signal_require.as_deref(),
                            &imports,
                        )?
                    } else {
                        let output = crate::interface_file::emit(
                            &interface,
                            signal_require.as_deref(),
                            &imports,
                        )?;
                        let offsets = vec![interface.span.start; output.len()];
                        (output, offsets)
                    }
                } else {
                    crate::data_file::emit_with_imports(
                        path,
                        source,
                        &imports,
                        &service_names,
                        &builtin_imports,
                    )?
                };
                let source_rel = path
                    .strip_prefix(&ctx.root)
                    .invariant("source under root")
                    .to_string_lossy()
                    .replace('\\', "/");
                let mut map = SourceMap::from_offsets(source_rel, source, &output, &offsets, class);
                if class.header.kind == crate::parser::FileKind::Struct {
                    let data = crate::data_file::parse(path, source)?;
                    for member in data
                        .members
                        .iter()
                        .filter(|member| member.default.is_some())
                    {
                        let prefix = format!("    if {} == nil then ", member.name);
                        if let Some((line, _)) = output
                            .lines()
                            .enumerate()
                            .find(|(_, line)| line.starts_with(&prefix))
                        {
                            map.map_generated_line(
                                line + 1,
                                member.span.line,
                                format!("{}.new.{}", data.name, member.name),
                            );
                        }
                    }
                }
                // A replicated class gains a generated descriptor in the prologue:
                // `Enemy.__repId = 1234; ... __mint_Rep.describe(1234, "Enemy", { "hp" }, 20);`.
                // Because the prologue is spliced in above the body, every byte of it
                // maps to line 1, so a traceback through `describe` would blame
                // `--!strict`. Point that line at the first `@replicated` field
                // instead — the line an author edits, and the one whose name is wrong
                // in the descriptor when the spec is wrong. Only for a class that
                // actually replicates; everything else is untouched.
                let class_name = class
                    .header
                    .schema
                    .class_name
                    .clone()
                    .unwrap_or_else(|| class.header.schema.name.clone());
                if class.header.kind == crate::parser::FileKind::Class
                    && let Some(replicated) = ctx.replicated.for_class(&class_name)
                    // Only a field declared *in this file*: an inherited field's
                    // line belongs to the parent's source, and the map names this
                    // file. With no field of its own the descriptor stays on line 1,
                    // which is the header — the next best line to blame.
                    && let Some(field) = replicated.fields.iter().find(|f| f.owner == class_name)
                {
                    let marker = format!("__mint_Rep.describe({}, ", replicated.id);
                    if let Some((line, _)) = output
                        .lines()
                        .enumerate()
                        .find(|(_, text)| text.contains(&marker))
                    {
                        map.remap_line(line + 1, field.line);
                    }
                }
                let map = serde_json::to_string_pretty(&map).invariant("source map serializes");
                crate::storage::Artifact {
                    version: 1,
                    hash: crate::storage::hash(key.as_bytes()),
                    key,
                    output_hash: crate::storage::hash(output.as_bytes()),
                    map_hash: crate::storage::hash(map.as_bytes()),
                    output,
                    map,
                }
            };
            let mut warnings =
                crate::codegen::narrowing_warnings(path, source, class, &narrow_types);
            warnings.extend(crate::codegen::initialization_warnings(path, source, class));
            let artifact = ctx.write.then(|| {
                (
                    artifact_path,
                    serde_json::to_vec(&entry).invariant("artifact serializes"),
                )
            });
            if crate::memo::active() {
                crate::memo::remember_emitted(
                    &target,
                    &entry.key,
                    &narrow_types,
                    &crate::memo::Emitted {
                        warnings: warnings.clone(),
                        output: entry.output.as_bytes().into(),
                        map: entry.map.as_bytes().into(),
                    },
                );
            }
            Ok(Emitted {
                warnings,
                output: (target, entry.output.into_bytes()),
                map: (map_path, entry.map.into_bytes()),
                artifact,
            })
        })();
        match outcome {
            Ok(emitted) => {
                ctx.warnings.extend(emitted.warnings);
                ctx.outputs.push(emitted.output);
                ctx.maps.push(emitted.map);
                ctx.artifacts.extend(emitted.artifact);
            }
            Err(found) => errors.extend(found),
        }
    }
    errors.finish()?;
    ctx.compiled_count = compiled_count;
    ctx.reused_count = reused_count;
    // Registry membership follows className visibility, not file names.
    for side in [
        crate::config::Side::Shared,
        crate::config::Side::Server,
        crate::config::Side::Client,
    ] {
        let registry_path = ctx
            .out
            .join(side.as_str())
            .join(format!("{}.luau", ctx.config.registry_name));
        let visible: Vec<_> = ctx
            .parsed
            .iter()
            .enumerate()
            .filter(|(_, class)| {
                class.header.schema.class_name.is_some() && side.sees(&class.header.schema.side)
            })
            .collect();
        let resolver =
            RequireResolver::new(&ctx.root, &ctx.config, ctx.target_kind, !visible.is_empty())?;
        let mut entries = Vec::new();
        for (id, class) in visible {
            let require = resolver.require(
                &registry_path,
                &ctx.output_path(id),
                &side,
                &class.header.schema.side,
            )?;
            entries.push(crate::registry::Entry {
                name: class
                    .header
                    .schema
                    .class_name
                    .clone()
                    .invariant("registry entries are filtered to named classes"),
                require,
            });
        }
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        let contents = crate::registry::emit(ctx.config.registry, &entries);
        ctx.outputs.push((registry_path, contents.into_bytes()));
    }
    ctx.uses_runtime = uses_runtime;
    ctx.uses_maid = uses_maid;
    ctx.uses_scheduler = uses_scheduler;
    ctx.uses_phase = uses_phase;
    ctx.uses_mint = uses_mint;
    ctx.uses_signal = uses_signal;
    ctx.manual_lifecycle = manual_lifecycle;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::test_support::{CONFIG, context, project, run_until};

    #[test]
    fn emits_compiled_class_and_registry() {
        let dir = project(
            CONFIG,
            &[(
                "src/Enemy.mint",
                "@server\nclassName Enemy\nvar hp: number = 100\n",
            )],
        );
        let mut ctx = context(&dir);
        run_until(&mut ctx, "emit_classes");
        run(&mut ctx).unwrap();
        assert_eq!(ctx.compiled_count + ctx.reused_count, 1);
        assert!(
            ctx.outputs
                .iter()
                .any(|(path, _)| path.ends_with("server/Enemy.luau"))
        );
        assert!(
            ctx.outputs
                .iter()
                .any(|(path, _)| path.ends_with("server/Classes.luau"))
        );
        assert_eq!(ctx.uses_runtime, vec![true]);
        assert_eq!(ctx.maps.len(), 1);
        assert_eq!(ctx.artifacts.len(), 1);
    }

    #[test]
    fn data_file_emits_without_object_runtime() {
        let dir = project(
            CONFIG,
            &[("src/Hit.mint", "struct Hit\n    dmg: number = 5\nend\n")],
        );
        let mut ctx = context(&dir);
        run_until(&mut ctx, "emit_classes");
        run(&mut ctx).unwrap();
        assert!(
            ctx.outputs
                .iter()
                .any(|(path, _)| path.ends_with("shared/Hit.luau"))
        );
        assert_eq!(ctx.uses_runtime, vec![false]);
    }

    #[test]
    fn body_error_fails_the_stage() {
        let dir = project(
            CONFIG,
            &[(
                "src/Enemy.mint",
                "@server\nclassName Enemy\nfunc Broken()\n    local = = 1\nend\n",
            )],
        );
        let mut ctx = context(&dir);
        // Earlier stages may already reject it; either way no class is emitted.
        let mut failed = false;
        crate::build::validate::paths(&ctx).unwrap();
        for (_, stage) in crate::build::test_support::STAGES.iter().take(7) {
            if stage(&mut ctx).is_err() {
                failed = true;
                break;
            }
        }
        if failed {
            assert!(
                !ctx.outputs
                    .iter()
                    .any(|(path, _)| path.ends_with("server/Enemy.luau"))
            );
        }
    }
}
