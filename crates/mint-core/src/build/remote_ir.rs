//! Stage: `@remote` IR.
//!
//! Reads: `inputs`, `index`, `parsed`, `config`, `plugins`, `src`, `out`,
//! `cache`, `root`.
//! Writes: `data_shapes`, `remotes`, `remote_sides`, facade/loader outputs in
//! `outputs`, `facade_maps` (also written under `cache/maps`), and
//! `remotes.ir.json`. Nothing is written to disk unless `write` is set.
//!
//! The IR is built before anything is emitted, so a bad `@remote` fails the
//! build without half-written output.
use super::{BuildContext, io_error};
use crate::diagnostics::Result;
use crate::invariant::Invariant;
use std::{fs, path::Path};

/// Collect the remote manifest, annotate schemas with it, and emit the
/// per-side facades and loaders.
pub(crate) fn run(ctx: &mut BuildContext) -> Result<()> {
    let remote_enabled = ctx.config.plugins.iter().any(|name| name == "replication");
    let mut data_shapes: Vec<crate::remote::DataShape> = Vec::new();
    for (path, source) in &ctx.inputs {
        if let Ok(crate::skeleton::ParsedFile::Data(file)) =
            crate::skeleton::parse_file(path, source, ctx.config.default_side)
        {
            let side = crate::parser::parse_header(path, source, ctx.config.default_side)
                .map(|header| header.schema.side)
                .unwrap_or(crate::config::Side::Shared);
            // Both enums and structs can be a remote parameter: an enum by its
            // member list, a struct by its field types.
            let is_enum = file.kind == crate::data_file::DataKind::Enum;
            data_shapes.push(crate::remote::DataShape {
                name: file.name.clone(),
                side,
                members: file.members.iter().map(|m| m.name.clone()).collect(),
                fields: file
                    .members
                    .iter()
                    .map(|m| (m.name.clone(), m.type_name.clone()))
                    .collect(),
                is_enum,
                // Data modules keep their source folder in the output, which is
                // where a facade must import them from.
                dir: Path::new(path)
                    .strip_prefix(&ctx.src)
                    .ok()
                    .and_then(|relative| relative.parent())
                    .map(|parent| parent.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_default()
                    .trim_matches('/')
                    .to_string(),
            });
        }
    }
    // Stored before anything below can fail: the replication stage reads the
    // data shapes, and it still runs when this stage reports an error (M3).
    ctx.data_shapes = data_shapes.clone();
    let remote_config = crate::remote::RemoteConfig::from_config(&ctx.config);
    let mut remotes =
        crate::remote::collect(&ctx.index, &data_shapes, &remote_config, remote_enabled)?;
    ctx.warnings.extend(crate::remote::limit_warnings(
        &remotes,
        &remote_config,
        &ctx.inputs,
    ));
    // Facade placement mirrors the class's folder below `src`, so both sides and
    // the loader agree on one path without any generated Luau knowing about it.
    for remote in &mut remotes.remotes {
        let path = Path::new(&remote.file);
        let relative = path.strip_prefix(&ctx.src).ok().unwrap_or(path);
        if let Some(parent) = relative.parent() {
            let dir = parent.to_string_lossy().replace('\\', "/");
            remote.dir = dir.trim_matches('/').to_string();
        }
    }
    crate::remote::annotate_schemas(&mut ctx.index, &remotes);
    // (server, client) loaders that exist for this build.
    let mut remote_sides = (false, false);
    if !remotes.is_empty() {
        // Facades and the per-side loader are wholly generated, so they are
        // written like pass-through files rather than compiled artifacts.
        use crate::remote_backend::{Backend, RemoteEventBackend};
        let backend = RemoteEventBackend::default();
        // Generated code names the project's actual shared tree, because a side
        // module cannot reach it through relative parents.
        let shared = crate::rojo::RojoMap::load(&ctx.root.join(&ctx.config.project))?
            .replicated_storage_child_for(&ctx.out.join("shared"))
            .unwrap_or_else(|| "Shared".into());
        for generated in backend
            .facades(&remotes, &shared)
            .into_iter()
            .chain(backend.loaders(&remotes, &shared, &remote_config.folder))
        {
            // Remember which sides got a loader: the bootstrap below must call
            // `load()` before any phase, and `outputs` is not on disk yet.
            if generated.path == "server/MintRemotes.luau" {
                remote_sides.0 = true;
            }
            if generated.path == "client/MintRemotes.luau" {
                remote_sides.1 = true;
            }
            // A generated file gets a map too, so `mint map` on a trace through
            // a facade lands on the `.mint` line that declared the remote.
            if let Some((file, line)) = &generated.origin {
                let target = ctx.out.join(&generated.path);
                let mut map_path = ctx
                    .cache
                    .join("maps")
                    .join(target.strip_prefix(&ctx.out).invariant("output under root"));
                map_path.set_extension("mintmap");
                if ctx.write
                    && let Some(parent) = map_path.parent()
                {
                    fs::create_dir_all(parent).map_err(|e| io_error(parent, e))?;
                }
                // Compared through `display_path` on both sides rather than as raw
                // `to_string_lossy` against the schema's string: those agree today
                // only because both derive from the same stripped root, and a
                // future change to either side would silently blank the source map
                // (the empty string below is the failure mode, and it produces a
                // map that points at line 1 of nothing).
                let source = ctx
                    .inputs
                    .iter()
                    .find(|(path, _)| crate::paths::display_path(path) == file.as_str())
                    .map(|(_, text)| text.as_str())
                    .unwrap_or("");
                let map =
                    crate::remote_backend::generated_map(file, source, &generated.source, *line);
                let encoded = serde_json::to_vec_pretty(&map).invariant("map serializes");
                if ctx.write {
                    fs::write(&map_path, &encoded).map_err(|e| io_error(&map_path, e))?;
                }
                ctx.facade_maps.push((map_path, encoded));
            }
            ctx.outputs
                .push((ctx.out.join(&generated.path), generated.source.into_bytes()));
        }
    }
    if !remotes.is_empty() && ctx.write {
        crate::remote::write_ir(&ctx.root, &ctx.config.cache, &remotes)
            .map_err(|e| io_error(&ctx.root.join(&ctx.config.cache), e))?;
    }
    ctx.data_shapes = data_shapes;
    ctx.remotes = remotes;
    ctx.remote_sides = remote_sides;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::test_support::{CONFIG, context, project, run_until};

    #[test]
    fn collects_declared_remotes_and_emits_loaders() {
        let dir = project(
            CONFIG,
            &[(
                "src/Shop.mint",
                "@server\nclassName Shop\n@remote\nstatic func Buy(player: Player, item: number)\nend\n",
            )],
        );
        let mut ctx = context(&dir);
        run_until(&mut ctx, "remote_ir");
        run(&mut ctx).unwrap();
        assert_eq!(ctx.remotes.remotes.len(), 1);
        assert_eq!(ctx.remotes.remotes[0].qualified_name, "Shop.Buy");
        assert!(ctx.remote_sides.0 || ctx.remote_sides.1);
        assert!(
            ctx.outputs
                .iter()
                .any(|(path, _)| path.ends_with("ShopRemotes.luau"))
        );
    }

    #[test]
    fn no_remotes_means_no_facades() {
        let dir = project(CONFIG, &[("src/Enemy.mint", "@server\nclassName Enemy\n")]);
        let mut ctx = context(&dir);
        run_until(&mut ctx, "remote_ir");
        run(&mut ctx).unwrap();
        assert!(ctx.remotes.is_empty());
        assert_eq!(ctx.remote_sides, (false, false));
        assert!(ctx.outputs.is_empty());
    }
}
