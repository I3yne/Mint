//! Stage: emit project-level modules.
//!
//! Reads: `inputs`, `parsed`, `index`, `parents`, `replicated`, `config`,
//! `out`, `root`, `src`, `target_kind`, the `uses_*` analysis vectors,
//! `manual_lifecycle`, `remote_sides`.
//! Writes: `outputs` (binding loader, bootstrap, replica facades, build
//! stamp), `system_layer_ids`, `system_startup`, `output_paths`, and
//! `remote_sides` (the binding loader may add the client loader).
use super::{BuildContext, RequireResolver, io_error};
use crate::diagnostics::Result;
use crate::invariant::Invariant;

/// Upper bound on how long the generated client bootstrap waits for its
/// ReplicatedStorage root before warning and continuing.
const CLIENT_WAIT_SECONDS: f64 = 5.0;

/// Emit the binding loader, per-side bootstraps, replica facades and the
/// build-identity stamp, then reject case-only output collisions.
pub(crate) fn run(ctx: &mut BuildContext) -> Result<()> {
    let mut system_layer_ids = std::collections::BTreeMap::new();
    let mut system_startup = std::collections::BTreeMap::new();
    for side in [crate::config::Side::Server, crate::config::Side::Client] {
        let selected: Vec<_> = ctx
            .parsed
            .iter()
            .enumerate()
            .filter(|(_, class)| {
                class.header.schema.is_system() && side.sees(&class.header.schema.side)
            })
            .map(|(id, _)| id)
            .collect();
        let layers = ctx.index.dependency_layers(&selected)?;
        let names = layers
            .iter()
            .map(|layer| {
                layer
                    .iter()
                    .map(|id| {
                        let schema = &ctx.parsed[*id].header.schema;
                        schema
                            .class_name
                            .clone()
                            .unwrap_or_else(|| schema.name.clone())
                    })
                    .collect()
            })
            .collect();
        system_startup.insert(side.as_str().to_owned(), names);
        system_layer_ids.insert(side.as_str().to_owned(), layers);
    }
    // Registry membership follows className visibility, not file names.
    // (Emitted by `emit_classes`; the bootstrap below only requires it.)
    let remote_config = crate::remote::RemoteConfig::from_config(&ctx.config);
    // Manual and automatic startup share the same idempotent client loader.
    // Explicit requires are needed even with a lazy registry.
    let binding_ids: Vec<_> = ctx
        .parsed
        .iter()
        .enumerate()
        .filter(|(_, class)| class.header.schema.annotations.iter().any(|a| a == "bind"))
        .map(|(id, _)| id)
        .collect();
    if !binding_ids.is_empty() {
        let loader = ctx.out.join("client/MintRemotes.luau");
        let resolver = RequireResolver::new(&ctx.root, &ctx.config, ctx.target_kind, true)?;
        let require_for =
            |target: &std::path::Path, side: &crate::config::Side| -> Result<String> {
                resolver.require(&loader, target, &crate::config::Side::Client, side)
            };
        let mut binding_load = String::new();
        for id in binding_ids {
            let require = require_for(&ctx.output_path(id), &crate::config::Side::Client)?;
            binding_load.push_str(&format!("    local _ = {require}\n"));
        }
        let binding = require_for(
            &ctx.out.join("shared/Mint/Binding.luau"),
            &crate::config::Side::Shared,
        )?;
        binding_load.push_str(&format!(
            "    local Binding = {binding}\n    Binding.start()\n"
        ));
        if ctx.config.mode == crate::config::Mode::Debug {
            let mint = require_for(
                &ctx.out.join("shared/Mint/Mint.luau"),
                &crate::config::Side::Shared,
            )?;
            binding_load.push_str(&format!(
                "    local Mint = {mint}\n    Mint.addLeakReporter(Binding.leakReport)\n"
            ));
        }
        if let Some((_, bytes)) = ctx.outputs.iter_mut().find(|(path, _)| *path == loader) {
            let existing = String::from_utf8(bytes.clone()).invariant("generated loader utf8");
            let marker = "    return MintRemotes\nend\n\nreturn MintRemotes\n";
            assert!(existing.contains(marker), "remote loader marker");
            *bytes = existing
                .replacen(marker, &format!("{binding_load}{marker}"), 1)
                .into_bytes();
        } else {
            let source = format!(
                "--!strict\n-- [mint] generated binding loader\ntype Loader = {{ loaded: boolean, load: () -> Loader }}\nlocal MintRemotes: Loader = {{ loaded = false, load = nil :: any }}\nfunction MintRemotes.load(): Loader\n    if MintRemotes.loaded then return MintRemotes end\n    MintRemotes.loaded = true\n{binding_load}    return MintRemotes\nend\nreturn MintRemotes\n"
            );
            ctx.outputs.push((loader, source.into_bytes()));
        }
        ctx.remote_sides.1 = true;
    }
    if ctx.config.bootstrap || ctx.manual_lifecycle {
        // Whether any class declares a remote, i.e. whether the replication
        // facades (and the `Net` they need) exist in this build. The bootstrap
        // uses it to decide whether it may touch `Net` at all.
        let has_remotes = ctx.index.has_remotes_at_least_one();
        let project_path = ctx.root.join(&ctx.config.project);
        let shared_root = if !ctx.config.bootstrap
            && ctx.target_kind == super::BuildTarget::Lune
            && !project_path.exists()
        {
            None
        } else {
            crate::rojo::RojoMap::load(&project_path)?
                .replicated_storage_child_for(&ctx.out.join("shared"))
        };
        for side in [crate::config::Side::Server, crate::config::Side::Client] {
            if !ctx.config.bootstrap
                && !ctx.parsed.iter().enumerate().any(|(id, class)| {
                    side.sees(&class.header.schema.side)
                        && (class.header.schema.is_system()
                            || (side == crate::config::Side::Server
                                && !class.header.schema.is_component()
                                && super::components_have_shutdown(&ctx.index, &ctx.parsed, id))
                            || (side == crate::config::Side::Server
                                && class
                                    .header
                                    .schema
                                    .ons
                                    .iter()
                                    .any(|handler| handler.target == "Shutdown")))
                })
            {
                continue;
            }
            let suffix = if side == crate::config::Side::Server {
                "server"
            } else {
                "client"
            };
            let bootstrap = ctx.out.join(side.as_str()).join(if ctx.config.bootstrap {
                format!("MintBootstrap.{suffix}.luau")
            } else {
                "MintLifecycle.luau".to_owned()
            });
            if !ctx.config.bootstrap
                && let Some((id, _)) = ctx
                    .parsed
                    .iter()
                    .enumerate()
                    .find(|(id, _)| ctx.output_path(*id) == bootstrap)
            {
                return Err(crate::diagnostics::Diagnostic::error(
                    "MINT0101",
                    &ctx.inputs[id].0,
                    &ctx.inputs[id].1,
                    crate::diagnostics::Span::new(&ctx.inputs[id].1, 0, 0),
                    "source output collides with generated MintLifecycle module",
                    "rename this source file",
                )
                .into());
            }
            let resolver = RequireResolver::new(&ctx.root, &ctx.config, ctx.target_kind, true)?;
            let require_for =
                |target: &std::path::Path, target_side: &crate::config::Side| -> Result<String> {
                    resolver.require(&bootstrap, target, &side, target_side)
                };
            let mint = require_for(
                &ctx.out.join("shared/Mint/Mint.luau"),
                &crate::config::Side::Shared,
            )?;
            let registry = require_for(
                &ctx.out
                    .join(side.as_str())
                    .join(format!("{}.luau", ctx.config.registry_name)),
                &side,
            )?;
            let mut contents = if ctx.config.bootstrap {
                String::from("--!strict\n-- [mint] generated bootstrap\n")
            } else {
                String::from(
                    "--!strict\n-- [mint] generated manual lifecycle setup\nlocal state = 0\nlocal function setup()\n",
                )
            };
            // The server never blocks on `game.Loaded`: server phase handlers
            // create the world, and a server started before any client joins
            // must not stall waiting for a load event (S07/D046).
            // The client may run before ReplicatedStorage content exists
            // (ReplicatedFirst, early StarterPlayerScripts), so it waits for the
            // mapped shared root first. The wait is generated inline, not through
            // the runtime, because the runtime itself lives under that root. It is
            // bounded: a missing root warns and then fails loudly on the first
            // require instead of suspending the bootstrap forever.
            if side == crate::config::Side::Client
                && let Some(root_name) = shared_root.clone()
            {
                let root = serde_json::to_string(&root_name)
                    .invariant("a string always serializes to JSON");
                contents.push_str(&format!(
                    "local __mint_replicated = game:GetService(\"ReplicatedStorage\")\n\
                     if not __mint_replicated:FindFirstChild({root}) then\n\
                     \x20   warn(\"Mint bootstrap: waiting up to {wait}s for ReplicatedStorage.\" .. {root})\n\
                     \x20   if not __mint_replicated:WaitForChild({root}, {wait}) then warn(\"Mint bootstrap: ReplicatedStorage.\" .. {root} .. \" missing after {wait}s; client modules will fail to load\") end\n\
                     end\n",
                    wait = CLIENT_WAIT_SECONDS,
                ));
            }
            contents.push_str(&format!("local Mint = {mint}\n"));
            if !ctx.replicated.is_empty() {
                let replication = require_for(
                    &ctx.out.join("shared/Mint/Replication.luau"),
                    &crate::config::Side::Shared,
                )?;
                contents.push_str(&format!("local Replication = {replication}\n"));
                if ctx.config.mode == crate::config::Mode::Debug {
                    contents.push_str("Replication.setDebug(true)\n");
                }
            }
            // Net's debug flag gates everything a developer needs in Studio and
            // nothing a player should pay for: client-side validation that raises
            // at the call site (so the traceback names the .mint line), the
            // `[mint net]` handler-error warning with its traceback, and the
            // violation warn. It defaults to false, and until this line existed
            // nothing in generated code ever turned it on -- so a debug build
            // behaved exactly like release no matter what `mode` said (BUG I, J).
            // It must be set before the remotes load, so the very first call is
            // already covered.
            // Only when `Net` is actually in the build. It joins the runtime
            // closure when a facade needs it, and a project with no remotes must
            // not pay for it -- so requiring it here unconditionally would write a
            // require for a file that was never emitted, and the project would
            // fail at start-up. `has_remotes` is the same condition that put it in
            // the closure.
            if ctx.config.mode == crate::config::Mode::Debug && has_remotes {
                let net = require_for(
                    &ctx.out.join("shared/Mint/Net.luau"),
                    &crate::config::Side::Shared,
                )?;
                contents.push_str(&format!("{net}.setDebug(true)\n"));
            }
            // Remote handlers must exist before any phase runs, because a phase
            // handler may fire one immediately. `load()` is idempotent.
            let has_loader = if side == crate::config::Side::Server {
                ctx.remote_sides.0
            } else {
                ctx.remote_sides.1
            };
            if has_loader {
                let loads = ctx.out.join(side.as_str()).join("MintRemotes.luau");
                let require = require_for(&loads, &side)?;
                contents.push_str(&format!(
                    "local MintRemotes = {require}\nMintRemotes.load()\n"
                ));
            }
            contents.push_str(&format!("local _ = {registry}\n"));
            let system_ids: Vec<usize> = ctx
                .parsed
                .iter()
                .enumerate()
                .filter(|(_, class)| {
                    class.header.schema.is_system() && side.sees(&class.header.schema.side)
                })
                .map(|(id, _)| id)
                .collect();
            let system_layers = &system_layer_ids[side.as_str()];
            let shutdown_ids: Vec<usize> = ctx
                .parsed
                .iter()
                .enumerate()
                .filter(|(id, class)| {
                    side.sees(&class.header.schema.side)
                        && !class.header.schema.is_component()
                        && (class.header.schema.is_system()
                            || (side == crate::config::Side::Server
                                && super::components_have_shutdown(&ctx.index, &ctx.parsed, *id))
                            || (side == crate::config::Side::Server
                                && class
                                    .header
                                    .schema
                                    .ons
                                    .iter()
                                    .any(|handler| handler.target == "Shutdown")))
                })
                .map(|(id, _)| id)
                .collect();
            let shutdown_layers = ctx.index.dependency_layers(&shutdown_ids)?;
            for (id, class) in ctx
                .parsed
                .iter()
                .enumerate()
                .filter(|(_, class)| side.sees(&class.header.schema.side))
            {
                let require = require_for(&ctx.output_path(id), &class.header.schema.side)?;
                if class.header.schema.is_system() {
                    contents.push_str(&format!("local __mint_system_{id} = ({require} :: any)\n"));
                } else {
                    contents.push_str(&format!("local _ = {require}\n"));
                }
            }
            if !system_ids.is_empty() || !shutdown_ids.is_empty() {
                if ctx.uses_phase.iter().any(|used| *used)
                    || ctx.uses_scheduler.iter().any(|used| *used)
                {
                    let schedule = require_for(
                        &ctx.out.join("shared/Mint/MintSchedule.luau"),
                        &crate::config::Side::Shared,
                    )?;
                    contents.push_str(&format!("local __mint_schedule = {schedule}\nMint.configure(__mint_schedule :: any)\n"));
                }
                if system_ids.iter().any(|id| ctx.uses_scheduler[*id]) {
                    let scheduler = require_for(
                        &ctx.out.join("shared/Mint/Scheduler.luau"),
                        &crate::config::Side::Shared,
                    )?;
                    contents.push_str(&format!("local __mint_scheduler = {scheduler}\n__mint_scheduler.configure(__mint_schedule :: any)\n"));
                }
                for id in &system_ids {
                    let schema = &ctx.parsed[*id].header.schema;
                    let identity =
                        serde_json::to_string(schema.class_name.as_deref().unwrap_or(&schema.name))
                            .invariant("a string always serializes to JSON");
                    for phase in ["PreStartup", "PostStartup"] {
                        contents.push_str(&format!("if __mint_system_{id}.__mint_phase_{phase} then Mint.registerPhase(\"{phase}\", {identity}, __mint_system_{id}.__mint_phase_{phase}) end\n"));
                    }
                    if ctx.uses_scheduler[*id] {
                        contents.push_str(&format!("for _, entry in __mint_system_{id}.__mint_static_handlers do __mint_scheduler.registerStatic(entry.event, 0, entry.run, {}, {identity}) end\n", ctx.config.mode == crate::config::Mode::Debug));
                    }
                }
                let needs_shutdown = (side == crate::config::Side::Server
                    && !shutdown_ids.is_empty())
                    || (side == crate::config::Side::Client
                        && system_ids
                            .iter()
                            .any(|id| ctx.parsed[*id].header.schema.uses_maid));
                for (phase, local_name) in [
                    ("Startup", "__mint_startup_layers"),
                    ("Shutdown", "__mint_shutdown_layers"),
                ] {
                    if (phase == "Startup" && system_ids.is_empty())
                        || (phase == "Shutdown" && !needs_shutdown)
                    {
                        continue;
                    }
                    contents.push_str(&format!("local {local_name} = {{\n"));
                    let layers = if phase == "Startup" {
                        system_layers
                    } else {
                        &shutdown_layers
                    };
                    for layer in layers {
                        contents.push_str("    { ");
                        for id in layer {
                            let schema = &ctx.parsed[*id].header.schema;
                            let identity = serde_json::to_string(
                                schema.class_name.as_deref().unwrap_or(&schema.name),
                            )
                            .invariant("a string always serializes to JSON");
                            let callback = if schema.is_system() {
                                format!("__mint_system_{id}.__mint_phase_{phase}")
                            } else {
                                format!("Mint.shutdownHandler({identity})")
                            };
                            contents.push_str(&format!(
                                "{{ name = {identity}, run = {callback} or function() end }}, "
                            ));
                        }
                        contents.push_str("},\n");
                    }
                    contents.push_str("}\n");
                }
                if side == crate::config::Side::Server && !shutdown_ids.is_empty() {
                    contents.push_str(&format!("game:BindToClose(function() Mint.runSystemShutdown(__mint_shutdown_layers, {}) end)\n", ctx.config.shutdown_timeout));
                } else if side == crate::config::Side::Client
                    && system_ids
                        .iter()
                        .any(|id| ctx.parsed[*id].header.schema.uses_maid)
                {
                    contents.push_str(&format!("script.Destroying:Connect(function() Mint.runSystemShutdown(__mint_shutdown_layers, {}) end)\n", ctx.config.shutdown_timeout));
                }
            }
            // Debug builds trace every phase/handler so a Studio startup stall
            // is visible in Output without a debugger (S07). Release stays quiet.
            if ctx.config.mode == crate::config::Mode::Debug {
                contents.push_str("Mint.setStartupTrace(true)\n");
            }
            // Replication starts after the phases, so a client's `onEach` and
            // `Added` connections made in a Startup handler are in place before
            // the first snapshot chunk arrives (3.7.1).
            let mut replication_start = None;
            if !ctx.replicated.is_empty() && ctx.config.bootstrap {
                // Every replicated class's client facade, loaded *before* the runtime
                // starts. The facade is what calls `describe`, and `describe` is what
                // makes a class key resolvable -- so a client that only required the
                // facades its own `.mint` files happen to reference could not resolve
                // the key of a class none of them reference, and the first Create for
                // it dropped the rest of the batch (D088). Eager loading here makes
                // the client's set of known keys the *project's* set, generated from
                // the IR, instead of a property of which files import which.
                //
                // Server-side builds skip this: the server describes its classes in
                // the compiled class body, and the facade is a client view.
                if side == crate::config::Side::Client {
                    for class in &ctx.replicated.replicated_classes {
                        if class.fields.is_empty() {
                            continue;
                        }
                        let name = class.qualified_name.clone();
                        let relative = std::path::Path::new(&class.file);
                        let below = relative
                            .strip_prefix(&ctx.src)
                            .ok()
                            .and_then(|path| path.parent())
                            .map(|parent| parent.to_string_lossy().replace('\\', "/"))
                            .unwrap_or_default();
                        let below = below.trim_matches('/').to_owned();
                        let facade = if below.is_empty() {
                            ctx.out.join("shared").join(format!("{name}Replica.luau"))
                        } else {
                            ctx.out
                                .join("shared")
                                .join(&below)
                                .join(format!("{name}Replica.luau"))
                        };
                        let require = require_for(&facade, &crate::config::Side::Shared)?;
                        contents.push_str(&format!("local _ = {require}\n"));
                    }
                }
                // Snapshot chunks use the project-wide budget; class-level
                // chunk options are retained in IR but currently warned/ignored.
                let report = if ctx.config.mode == crate::config::Mode::Debug
                    && ctx.config.replication_report > 0.0
                {
                    format!(", report = {}", ctx.config.replication_report)
                } else {
                    String::new()
                };
                replication_start = Some(format!(
                    "Replication.start({{ folder = \"{folder}\", chunk = {chunk}, \
                     rate = {rate}, maxBatchValues = {max_values}, audit = {audit}{report} }})\n",
                    folder = remote_config.folder,
                    chunk = ctx.config.replication_snapshot_chunk,
                    rate = ctx.config.replication_rate,
                    max_values = ctx.config.replication_max_batch_values,
                    audit = ctx.config.replication_audit,
                ));
            }
            if ctx.config.bootstrap {
                contents.push_str(&format!(
                    "Mint.runPhases({}{})\n",
                    ctx.config.startup_warn_seconds,
                    if system_ids.is_empty() {
                        ""
                    } else {
                        ", __mint_startup_layers"
                    }
                ));
                if let Some(start) = replication_start {
                    contents.push_str(&start);
                }
            } else {
                if !system_ids.is_empty() {
                    contents.push_str("Mint.setSystemLayers(__mint_startup_layers)\n");
                }
                contents.push_str("end\nlocal function load()\nif state == 2 then return end\nif state ~= 0 then error(\"Mint lifecycle setup already running or failed; do not retry\", 2) end\nstate = 1\nlocal ok, message = (pcall :: any)(setup)\nif not ok then state = -1; error(message, 0) end\nstate = 2\nend\nreturn { load = load }\n");
            }

            ctx.outputs.push((bootstrap, contents.into_bytes()));
        }
        // One build-identity module, generated from the same `config.mode` the
        // bootstrap used. Studio has no other way to answer "which build am I
        // running": `out/` carries no stamp, the Rojo project does not name a mode,
        // and a probe that derives the answer from a runtime flag only proves the
        // flag's value, not that the files on disk are the ones it built (D089).
        //
        // A stale `out/` and a mixed debug/release build are the two ways a session
        // prints `build=release debug=true`; both are visible against this module
        // because it is regenerated on every build *and* depends on nothing else.
        let stamp_path = ctx.out.join("shared").join("MintBuildInfo.luau");
        let stamp = format!(
            "--!strict\n\
             -- Generated by Mint on every build; do not edit.\n\
             -- Which build these files are. The probe prints it so a stale `out/` or a\n\
             -- mixed debug/release pair is visible instead of inferred.\n\
             return {{\n\
             \x20   mode = \"{mode}\",\n\
             \x20   debug = {debug},\n\
             \x20   mintVersion = \"{version}\",\n\
             \x20   startupWarnSeconds = {warn},\n\
             }}\n",
            mode = if ctx.config.mode == crate::config::Mode::Debug {
                "debug"
            } else {
                "release"
            },
            debug = ctx.config.mode == crate::config::Mode::Debug,
            version = env!("CARGO_PKG_VERSION"),
            warn = ctx.config.startup_warn_seconds,
        );
        ctx.outputs.push((stamp_path, stamp.into_bytes()));
    }
    // A client cannot require a `@server` class module, so the replica API lives
    // in its own shared file, exactly as `<Class>Remotes.luau` does. This is what
    // makes `Enemy.onEach(...)` resolve in client code (D077).
    if !ctx.replicated.replicated_classes.is_empty() {
        let shared = crate::rojo::RojoMap::load(&ctx.root.join(&ctx.config.project))?
            .replicated_storage_child_for(&ctx.out.join("shared"))
            .unwrap_or_else(|| "Shared".into());
        for class in &ctx.replicated.replicated_classes {
            if class.fields.is_empty() {
                continue;
            }
            // `<Folder>/<Class>Replica.luau`, mirroring the source layout the same
            // way `facade_output_path` does for remotes.
            let relative = std::path::Path::new(&class.file);
            let below = relative
                .strip_prefix(&ctx.src)
                .ok()
                .and_then(|path| path.parent())
                .map(|parent| parent.to_string_lossy().replace('\\', "/"))
                .unwrap_or_default();
            let below = below.trim_matches('/').to_owned();
            // `qualified_name` is already the bare class name: `collect` builds
            // it with `qualified()`, which is `class_name` or the file stem.
            let name = class.qualified_name.clone();
            let target = if below.is_empty() {
                ctx.out.join("shared").join(format!("{name}Replica.luau"))
            } else {
                ctx.out
                    .join("shared")
                    .join(&below)
                    .join(format!("{name}Replica.luau"))
            };
            let contents = if class.singleton {
                let source_class = ctx
                    .parsed
                    .iter()
                    .find(|candidate| {
                        candidate
                            .header
                            .schema
                            .class_name
                            .as_deref()
                            .unwrap_or(&candidate.header.schema.name)
                            == name
                            && candidate.header.schema.is_system()
                    })
                    .invariant("singleton source class");
                let enums = ctx
                    .parsed
                    .iter()
                    .enumerate()
                    .filter(|(_, candidate)| candidate.header.kind == crate::parser::FileKind::Enum)
                    .map(|(i, _)| {
                        crate::data_file::parse(&ctx.inputs[i].0, &ctx.inputs[i].1).map(|data| {
                            (
                                data.name,
                                data.members.into_iter().map(|member| member.name).collect(),
                            )
                        })
                    })
                    .collect::<Result<Vec<_>>>()?;
                let defaults = source_class
                    .fields
                    .iter()
                    .filter_map(|field| {
                        let value = field.initializer.as_ref()?;
                        (class
                            .fields
                            .iter()
                            .any(|replicated| replicated.name == field.name)
                            && crate::codegen::constant_initializer(value, &enums))
                        .then(|| (field.name.clone(), value.clone()))
                    })
                    .collect::<Vec<_>>();
                crate::replication::render_singleton_facade(
                    &name,
                    class,
                    &shared,
                    &defaults,
                    ctx.config.mode == crate::config::Mode::Debug,
                )
            } else {
                crate::replication::render_replica_facade(&name, class, &shared)
            };
            ctx.outputs.push((target, contents.into_bytes()));
        }
    }
    // A Linux checkout can contain output paths Windows cannot represent. Reject
    // case-only collisions before persistence instead of silently overwriting.
    let mut folded_outputs = std::collections::BTreeMap::<String, &std::path::Path>::new();
    for (path, _) in &ctx.outputs {
        let relative = path.strip_prefix(&ctx.out).invariant("output under root");
        let folded = crate::paths::display_path(relative).to_lowercase();
        if let Some(previous) = folded_outputs.insert(folded, relative)
            && previous != relative
        {
            return Err(io_error(
                path,
                format!(
                    "output path conflicts by case with '{}'",
                    crate::paths::display_path(previous)
                ),
            ));
        }
    }
    ctx.system_layer_ids = system_layer_ids;
    ctx.system_startup = system_startup;
    ctx.output_paths = ctx.outputs.iter().map(|(path, _)| path.clone()).collect();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::test_support::{CONFIG, context, project, run_until};

    #[test]
    fn emits_bootstrap_and_build_stamp() {
        let dir = project(
            CONFIG,
            &[(
                "src/Enemy.mint",
                "@server\nclassName Enemy\nvar hp: number = 100\n",
            )],
        );
        let mut ctx = context(&dir);
        run_until(&mut ctx, "emit_project");
        run(&mut ctx).unwrap();
        for name in [
            "server/MintBootstrap.server.luau",
            "client/MintBootstrap.client.luau",
            "shared/MintBuildInfo.luau",
        ] {
            assert!(
                ctx.outputs.iter().any(|(path, _)| path.ends_with(name)),
                "missing {name}"
            );
        }
        assert_eq!(ctx.output_paths.len(), ctx.outputs.len());
    }

    #[test]
    fn replica_facade_emitted_for_replicated_class() {
        let dir = project(
            CONFIG,
            &[(
                "src/Enemy.mint",
                "@server\n@replicated\nclassName Enemy\n@replicated var hp: number = 100\n",
            )],
        );
        let mut ctx = context(&dir);
        run_until(&mut ctx, "emit_project");
        run(&mut ctx).unwrap();
        assert!(
            ctx.outputs
                .iter()
                .any(|(path, _)| path.ends_with("shared/EnemyReplica.luau"))
        );
    }

    #[test]
    fn system_startup_layers_follow_dependencies() {
        let dir = project(
            CONFIG,
            &[
                (
                    "src/First.mint",
                    "@server\nextends System\nclassName First\nvar ready: boolean = false\n",
                ),
                (
                    "src/Second.mint",
                    "@server\nextends System\nclassName Second\non Startup()\n    print(First.ready)\nend\n",
                ),
            ],
        );
        let mut ctx = context(&dir);
        run_until(&mut ctx, "emit_project");
        run(&mut ctx).unwrap();
        let server = &ctx.system_startup["server"];
        let position = |name: &str| {
            server
                .iter()
                .position(|layer| layer.iter().any(|system| system == name))
                .unwrap()
        };
        assert!(position("First") < position("Second"));
    }
}
