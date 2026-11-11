use std::{
    path::{Path, PathBuf},
    process::Command,
};

pub fn analyzer_path(root: &Path, configured: &Path) -> PathBuf {
    if configured.is_absolute() || configured.components().count() == 1 {
        configured.to_owned()
    } else {
        root.join(configured)
    }
}

pub fn run(root: &Path) -> Result<(), String> {
    let root = mint_core::paths::canonical(root).map_err(|e| format!("{}: {e}", root.display()))?;
    let (config, warnings) = mint_core::config::Config::load(&root).map_err(|e| e.to_string())?;
    for warning in warnings.0 {
        eprintln!("{warning}");
    }
    let mut errors = Vec::new();
    if !root.join(&config.src).is_dir() {
        errors.push(format!(
            "source directory does not exist: {}",
            mint_core::paths::display_path(&root.join(&config.src))
        ));
    }
    if let Err(e) = mint_core::rojo::RojoMap::load(&root.join(&config.project)) {
        errors.push(e.to_string());
    }
    if !root.join(&config.definitions).is_file() {
        errors.push(format!(
            "definitions file does not exist: {}",
            mint_core::paths::display_path(&root.join(&config.definitions))
        ));
    }
    for (name, executable, expected) in [
        ("luau-lsp", analyzer_path(&root, &config.analyzer), "1.70.1"),
        ("rojo", PathBuf::from("rojo"), "7.7.1"),
    ] {
        match Command::new(&executable)
            .arg("--version")
            .current_dir(&root)
            .output()
        {
            Ok(output) if output.status.success() => {
                let version = String::from_utf8_lossy(&output.stdout).trim().to_owned();
                println!("{name}: {version}");
                if !version
                    .split(|c: char| !(c.is_ascii_digit() || c == '.'))
                    .any(|v| v == expected)
                {
                    errors.push(format!("{name} expected {expected}, found {version}"));
                }
            }
            Ok(output) => errors.push(format!(
                "{name} --version failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            )),
            Err(e) => errors.push(format!("cannot run {name} ({}): {e}", executable.display())),
        }
    }
    if errors.is_empty() {
        println!("Project configuration and tools are ready.");
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}
