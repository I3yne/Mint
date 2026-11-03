use mint_core::{build, config::Side, skeleton};
use std::{env, path::Path, process::ExitCode};

fn run() -> std::result::Result<(), String> {
    let mut args = env::args().skip(1);
    match args.next().as_deref() {
        Some("build") => {
            let root = args.next().unwrap_or_else(|| ".".into());
            if args.next().is_some() {
                return Err("usage: mint build [project-directory]".into());
            }
            let files = build::build(Path::new(&root)).map_err(|e| e.to_string())?;
            for file in &files {
                println!("{}", file.display());
            }
            println!("Built {} file(s).", files.len());
            Ok(())
        }
        Some("schema") => {
            let file = args.next().ok_or("usage: mint schema <file.mint>")?;
            if args.next().is_some() {
                return Err("usage: mint schema <file.mint>".into());
            }
            let path = Path::new(&file);
            let text =
                std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
            let class = skeleton::parse_class(path, &text, Some(Side::Shared))
                .map_err(|e| e.to_string())?;
            println!(
                "{}",
                serde_json::to_string_pretty(&class.header.schema).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        Some("--version" | "-V") => {
            println!("Mint {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        _ => Err(
            "usage: mint build [project-directory] | mint schema <file.mint> | mint --version"
                .into(),
        ),
    }
}
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
