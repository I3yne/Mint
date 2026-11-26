//! Stage: persist.
//!
//! Reads: `outputs`, `maps`, `artifacts`, `root`, `out`, `cache`,
//! `system_startup`.
//! Writes: `written` (number of files written to disk). With `write` unset
//! it only validates and leaves `outputs` and `maps` in place.
use super::BuildContext;
use crate::diagnostics::Result;

/// Write every emitted file, map and artifact to disk (or, for a check,
/// validate them without writing).
pub(crate) fn run(ctx: &mut BuildContext) -> Result<()> {
    if !ctx.write {
        // A check runs the same validation (paths inside the compiler-owned
        // roots, no duplicates, a readable manifest) and leaves the emitted
        // files in the context for the caller.
        let mut files = ctx.outputs.clone();
        files.extend(ctx.maps.iter().cloned());
        crate::storage::persist(
            &ctx.root,
            &ctx.out,
            &ctx.cache,
            &files,
            &ctx.system_startup,
            false,
        )?;
        return Ok(());
    }
    let mut files = std::mem::take(&mut ctx.outputs);
    files.extend(std::mem::take(&mut ctx.maps));
    files.extend(std::mem::take(&mut ctx.artifacts));
    ctx.written = crate::storage::persist(
        &ctx.root,
        &ctx.out,
        &ctx.cache,
        &files,
        &ctx.system_startup,
        true,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::test_support::{CONFIG, context, project, run_until};

    #[test]
    fn writes_emitted_files_to_disk() {
        let dir = project(CONFIG, &[("src/Enemy.mint", "@server\nclassName Enemy\n")]);
        let mut ctx = context(&dir);
        run_until(&mut ctx, "persist");
        run(&mut ctx).unwrap();
        assert!(ctx.written > 0);
        assert!(dir.0.join("out/server/Enemy.luau").exists());
        assert!(ctx.outputs.is_empty(), "outputs are moved into storage");
    }

    #[test]
    fn second_run_writes_nothing_new() {
        let dir = project(CONFIG, &[("src/Enemy.mint", "@server\nclassName Enemy\n")]);
        let mut first = context(&dir);
        run_until(&mut first, "persist");
        run(&mut first).unwrap();
        let mut second = context(&dir);
        run_until(&mut second, "persist");
        run(&mut second).unwrap();
        assert_eq!(second.written, 0);
    }
}
