//! Stage: `@replicated` IR.
//!
//! `collect` reads `inputs`, `parsed`, `index`, `data_shapes`, `config` and
//! writes `replicated` and `warnings`.
//! `commit` reads `replicated`, annotates `index`, and writes
//! `replication.ir.json` under the cache.
//!
//! The two halves are separate because `validate::replicated_writes` runs
//! between them: the IR file is only written for a project that passed the
//! external-write scan, exactly as before the split.
//!
//! This is a separate manifest from remotes because it has a separate reader:
//! the client bootstrap and the runtime load it without touching remotes.
use super::{BuildContext, io_error};
use crate::diagnostics::{Diagnostic, Result};

/// Collect the replication manifest and warn about ignored class-level chunk
/// options.
pub(crate) fn collect(ctx: &mut BuildContext) -> Result<()> {
    let remote_enabled = ctx.config.plugins.iter().any(|name| name == "replication");
    let remote_config = crate::remote::RemoteConfig::from_config(&ctx.config);
    let replicated = crate::replication::collect(
        &ctx.index,
        &remote_config,
        &ctx.data_shapes,
        remote_enabled,
        (
            ctx.config.replication_rate,
            ctx.config.replication_snapshot_chunk,
        ),
    )?;
    // The IR retains per-class snapshot chunks for a future scheduler, but the
    // current sender only uses the project-wide budget. Never silently imply
    // that an explicit class option changes wire behavior.
    for (id, class) in ctx.parsed.iter().enumerate() {
        let Some(options) = class.header.schema.annotation_args.get("replicated") else {
            continue;
        };
        if !options.split(',').any(|part| {
            part.split_once('=')
                .is_some_and(|(key, _)| key.trim() == "chunk")
        }) {
            continue;
        }
        let (path, source) = &ctx.inputs[id];
        let tokens = crate::lexer::tokenize(path, source)?;
        for range in &class.header.annotation_ranges {
            let header: Vec<_> = tokens
                .iter()
                .filter(|token| {
                    !token.trivia && token.span.start >= range.start && token.span.end <= range.end
                })
                .collect();
            if header.get(1).is_none_or(|token| token.text != "replicated") {
                continue;
            }
            if let Some(pair) = header
                .windows(2)
                .find(|pair| pair[0].text == "chunk" && pair[1].text == "=")
            {
                ctx.warnings.push(Diagnostic::error("MINT1215", path, source, pair[0].span.clone(), "class-level `@replicated(chunk = ...)` is ignored", "remove `chunk` and configure the project-wide `replicationSnapshotChunk` instead").warning());
            }
        }
    }
    ctx.replicated = replicated;
    Ok(())
}

/// Annotate schemas with the collected manifest and write the IR file.
pub(crate) fn commit(ctx: &mut BuildContext) -> Result<()> {
    crate::replication::annotate_schemas(&mut ctx.index, &ctx.replicated);
    if ctx.write {
        crate::replication::write_ir(&ctx.root, &ctx.config.cache, &ctx.replicated)
            .map_err(|e| io_error(&ctx.root.join(&ctx.config.cache), e))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::test_support::{CONFIG, context, project, run_until};

    const ENEMY: &str = "@server\n@replicated\nclassName Enemy\n@replicated var hp: number = 100\n";

    #[test]
    fn collects_replicated_classes_and_commit_writes_the_ir() {
        let dir = project(CONFIG, &[("src/Enemy.mint", ENEMY)]);
        let mut ctx = context(&dir);
        run_until(&mut ctx, "replication_collect");
        collect(&mut ctx).unwrap();
        assert_eq!(ctx.replicated.replicated_classes.len(), 1);
        assert_eq!(ctx.replicated.replicated_classes[0].qualified_name, "Enemy");
        commit(&mut ctx).unwrap();
        // The IR lands in the project's cache, wherever the process runs from.
        assert!(ctx.cache.join("replication.ir.json").is_file());
        // `commit` copies the manifest into the class schema.
        let schema = &ctx.index.classes()[0].schema;
        assert!(schema.replication_id.is_some());
        assert!(
            schema
                .fields
                .iter()
                .any(|field| field.name == "hp" && field.replication_index.is_some())
        );
    }

    #[test]
    fn no_replication_means_empty_manifest() {
        let dir = project(CONFIG, &[("src/Enemy.mint", "@server\nclassName Enemy\n")]);
        let mut ctx = context(&dir);
        run_until(&mut ctx, "replication_collect");
        collect(&mut ctx).unwrap();
        assert!(ctx.replicated.is_empty());
    }

    #[test]
    fn class_level_chunk_option_warns() {
        let dir = project(
            CONFIG,
            &[(
                "src/Enemy.mint",
                "@server\n@replicated(chunk = 4)\nclassName Enemy\n@replicated var hp: number = 100\n",
            )],
        );
        let mut ctx = context(&dir);
        run_until(&mut ctx, "replication_collect");
        collect(&mut ctx).unwrap();
        assert!(ctx.warnings.iter().any(|w| w.code == "MINT1215"));
    }
}
