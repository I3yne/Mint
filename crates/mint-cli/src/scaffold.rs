use std::{fs, io::Write, path::Path};

const PROJECT: &str = r#"{
  "name": "MintProject",
  "tree": {
    "$className": "DataModel",
    "ReplicatedStorage": { "MintShared": { "$path": "out/shared" } },
    "ServerScriptService": { "MintServer": { "$path": "out/server" } },
    "StarterPlayer": { "StarterPlayerScripts": { "MintClient": { "$path": "out/client" } } }
  }
}
"#;
const SAMPLE: &str = "--!strict\nclassName Hello\n\nvar message := \"Hello, Mint!\"\n\nfunc GetMessage(): string\n    return message\nend\n";

/// Create only new files, never clobber an existing project.
pub fn init(root: &Path) -> Result<(), String> {
    let config = mint_core::config::DEFAULT_CONFIG
        .replace("analyzer = tools/luau-lsp", "analyzer = luau-lsp")
        .replace(
            "definitions = spikes/analyze/globalTypes.d.luau",
            "definitions = definitions/globalTypes.d.luau",
        )
        // A new project is strict, and says so where a build can read it:
        // `out/` may be deleted, `mint.config` is the project (D177).
        // (`init_says_type_strict_and_a_build_brings_the_file_back` fails if
        // the default config's line changes and this no longer matches.)
        .replace("typeStrict = false", "typeStrict = true ");
    let files = [
        ("mint.config", config.as_bytes()),
        ("default.project.json", PROJECT.as_bytes()),
        ("src/Hello.mint", SAMPLE.as_bytes()),
        (
            "out/.luaurc",
            mint_core::storage::STRICT_OUT_LUAURC.as_bytes(),
        ),
        (
            ".gitignore",
            b"/.mint/\n/out/*\n!/out/.luaurc\n*.rbxl\n*.rbxlx\n".as_slice(),
        ),
        (
            "definitions/globalTypes.d.luau",
            include_bytes!("../../../spikes/analyze/globalTypes.d.luau").as_slice(),
        ),
    ];
    // Validation first: a failing invocation must not leave anything behind,
    // so nothing is created until every check below has passed. (All the
    // checks tolerate a root that does not exist yet.)
    for dir in [
        "src",
        "out",
        "out/shared",
        "out/server",
        "out/client",
        "definitions",
    ] {
        let path = root.join(dir);
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => {
                return Err(format!("{} is not a regular directory", path.display()));
            }
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("{}: {e}", path.display())),
        }
    }
    for (name, _) in files {
        let path = root.join(name);
        match fs::symlink_metadata(&path) {
            Ok(_) => {
                return Err(format!(
                    "{} already exists; refusing to overwrite",
                    path.display()
                ));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("{}: {e}", path.display())),
        }
    }
    fs::create_dir_all(root).map_err(|e| format!("{}: {e}", root.display()))?;
    for dir in [
        "src",
        "out",
        "out/shared",
        "out/server",
        "out/client",
        "definitions",
    ] {
        fs::create_dir_all(root.join(dir))
            .map_err(|e| format!("{}: {e}", root.join(dir).display()))?;
    }
    for (name, contents) in files {
        let path = root.join(name);
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        file.write_all(contents)
            .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    println!(
        "Initialized Mint project in {}",
        mint_core::paths::display_path(root)
    );
    Ok(())
}
