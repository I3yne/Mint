//! Stage: persist.
//!
//! Reads: `outputs`, `maps`, `artifacts`, `root`, `out`, `cache`,
//! `system_startup`.
//! Writes: `written` (number of files written to disk) and `strict_luaurc`.
//! With `write` unset it only validates and leaves `outputs` and `maps` in
//! place.
//!
//! `<out>/.luaurc` is not one of the emitted files. A project that says
//! `typeStrict = true` gets it back when it is missing; an existing one is
//! never touched, and no other project gets one (D177).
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
    if ctx.config.type_strict {
        ctx.strict_luaurc = crate::storage::ensure_strict_luaurc(&ctx.root, &ctx.out)?;
        ctx.written += usize::from(ctx.strict_luaurc.is_some());
    }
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

    const ENEMY: &[(&str, &str)] = &[("src/Enemy.mint", "@server\nclassName Enemy\n")];

    fn persist(dir: &crate::build::test_support::TempProject) -> BuildContext {
        let mut ctx = context(dir);
        run_until(&mut ctx, "persist");
        run(&mut ctx).unwrap();
        ctx
    }

    /// D177: a `typeStrict = true` project gets `out/.luaurc` back.
    #[test]
    fn a_strict_project_gets_its_luaurc_back() {
        let dir = project(&format!("{CONFIG}typeStrict = true\n"), ENEMY);
        let path = dir.0.join("out/.luaurc");
        let first = persist(&dir);
        assert_eq!(first.strict_luaurc.as_deref(), Some(path.as_path()));
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            crate::storage::STRICT_OUT_LUAURC
        );
        // It is not an emitted file: the build does not list it, and a later
        // build does not write it again.
        assert!(!first.output_paths.contains(&path));
        let second = persist(&dir);
        assert_eq!((second.written, second.strict_luaurc.clone()), (0, None));
        // Deleted: it is back, and that is the one file this build wrote.
        std::fs::remove_file(&path).unwrap();
        let third = persist(&dir);
        assert_eq!(third.written, 1);
        assert_eq!(third.strict_luaurc.as_deref(), Some(path.as_path()));
        assert!(path.is_file());
    }

    /// Negative controls: a project that did not ask for strict mode gets no
    /// file, and a file the project wrote itself is left byte for byte.
    #[test]
    fn no_luaurc_without_type_strict_and_an_existing_one_is_kept() {
        for config in [CONFIG.to_owned(), format!("{CONFIG}typeStrict = false\n")] {
            let dir = project(&config, ENEMY);
            assert_eq!(persist(&dir).strict_luaurc, None);
            assert!(!dir.0.join("out/.luaurc").exists(), "{config}");
        }
        let dir = project(&format!("{CONFIG}typeStrict = true\n"), ENEMY);
        let path = dir.0.join("out/.luaurc");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let own = "{\"languageMode\": \"nonstrict\", \"lint\": {\"LocalUnused\": false}}\n";
        std::fs::write(&path, own).unwrap();
        assert_eq!(persist(&dir).strict_luaurc, None);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), own);
    }

    /// A check (`write` unset) creates nothing, strict or not.
    #[test]
    fn a_check_does_not_write_the_luaurc() {
        let dir = project(&format!("{CONFIG}typeStrict = true\n"), ENEMY);
        let mut ctx = context(&dir);
        ctx.write = false;
        run_until(&mut ctx, "persist");
        run(&mut ctx).unwrap();
        assert_eq!(ctx.strict_luaurc, None);
        assert!(!dir.0.join("out/.luaurc").exists());
    }
}
