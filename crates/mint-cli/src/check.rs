use mint_core::{
    build::{self, BuildTarget},
    diagnostics::{Diagnostic, Severity},
    sourcemap::SourceMap,
};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

fn mint_diagnostic(d: &Diagnostic) -> Value {
    json!({"code": d.code, "severity": d.severity, "message": d.message, "file": d.file,
        "line": d.span.line, "column": d.span.column, "fix": d.fix, "related": d.related, "generated": false})
}

fn parse_analyzer(
    line: &str,
    root: &Path,
    out: &Path,
    cache: &Path,
    failed: bool,
) -> Option<Value> {
    let (location, description) = line.split_once(": ")?;
    let (file, range) = location.rsplit_once(':')?;
    let (line, column) = range.split('-').next()?.split_once('.')?;
    let line: usize = line.parse().ok()?;
    let column: usize = column.parse().ok()?;
    if line == 0 || column == 0 {
        return None;
    }
    let (code, message) = description
        .split_once(": ")
        .unwrap_or(("Luau", description));
    // luau-lsp annotates sourcemap-backed paths with a DataModel instance.
    let file = if file.ends_with(']') {
        file.rsplit_once(" [game/").map_or(file, |(path, _)| path)
    } else {
        file
    };
    let path = root.join(file);
    let path = fs::canonicalize(&path).unwrap_or(path);
    let mut source = path.clone();
    let mut source_line = line;
    let mut source_column = column;
    let mut generated = false;
    if let Ok(relative) = path.strip_prefix(out) {
        let mut map_path = cache.join("maps").join(relative);
        map_path.set_extension("mintmap");
        if let Ok(bytes) = fs::read(map_path)
            && let Ok(map) = serde_json::from_slice::<SourceMap>(&bytes)
            && map.version == 1
            && let Some((mapped_line, mapped_column)) = map.lookup(line, column)
        {
            generated = line > map.line_count;
            source = root.join(map.source);
            source_line = mapped_line;
            source_column = mapped_column;
        }
    }
    Some(
        json!({"code": format!("Luau.{code}"), "severity": if failed && matches!(code, "TypeError" | "SyntaxError" | "ParseError") { "error" } else { "warning" },
        "message": message, "file": source.display().to_string(), "line": source_line,
        "column": source_column, "generated": generated}),
    )
}

fn render(diagnostics: &[Value], json_format: bool) {
    if json_format {
        println!(
            "{}",
            serde_json::to_string(diagnostics).expect("diagnostics serialize")
        );
    } else {
        for d in diagnostics {
            eprintln!(
                "{}:{}:{}: {}: {}: {}{}",
                d["file"].as_str().unwrap_or(""),
                d["line"],
                d["column"],
                d["severity"].as_str().unwrap_or("error"),
                d["code"].as_str().unwrap_or(""),
                d["message"].as_str().unwrap_or(""),
                if d["generated"].as_bool().unwrap_or(false) {
                    " (generated code)"
                } else {
                    ""
                }
            );
            if let (Some(file), Some(line), Some(column)) =
                (d["file"].as_str(), d["line"].as_u64(), d["column"].as_u64())
                && let Ok(source) = fs::read_to_string(file)
                && let Some(text) = source.lines().nth(line.saturating_sub(1) as usize)
            {
                let indent: String = text
                    .chars()
                    .take(column.saturating_sub(1) as usize)
                    .map(|ch| if ch == '\t' { '\t' } else { ' ' })
                    .collect();
                eprintln!("  {text}\n  {indent}^");
            }
            if let Some(fix) = d.get("fix").and_then(Value::as_str) {
                eprintln!("fix: {fix}");
            } else {
                eprintln!("fix: correct the reported Luau issue");
            }
            if let Some(related) = d.get("related").and_then(Value::as_array) {
                for location in related.iter().filter_map(Value::as_str) {
                    eprintln!("related: {location}");
                }
            }
        }
        if diagnostics.is_empty() {
            println!("Mint check passed.");
        }
    }
}

struct Temporary(PathBuf);
impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

pub fn run(root: &Path, json_format: bool, deny_warnings: bool) -> Result<(), String> {
    let root = fs::canonicalize(root).map_err(|e| format!("{}: {e}", root.display()))?;
    let report = match build::build_report(&root, BuildTarget::Roblox) {
        Ok(report) => report,
        Err(errors) => {
            let diagnostics: Vec<_> = errors.0.iter().map(mint_diagnostic).collect();
            render(&diagnostics, json_format);
            return Err(String::new());
        }
    };
    let mut diagnostics: Vec<_> = report.warnings.iter().map(mint_diagnostic).collect();
    let (config, _) = mint_core::config::Config::load(&root).map_err(|e| e.to_string())?;
    let rojo = Command::new("rojo")
        .args(["sourcemap"])
        .arg(&config.project)
        .current_dir(&root)
        .output()
        .map_err(|e| format!("cannot run rojo sourcemap: {e}"))?;
    if !rojo.status.success() {
        return Err(format!(
            "rojo sourcemap failed: {}",
            String::from_utf8_lossy(&rojo.stderr)
        ));
    }
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let temp = Temporary(
        std::env::temp_dir().join(format!("mint-check-{}-{unique}.json", std::process::id())),
    );
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp.0)
        .map_err(|e| e.to_string())?;
    file.write_all(&rojo.stdout).map_err(|e| e.to_string())?;
    drop(file);
    let analyzer = crate::doctor::analyzer_path(&root, &config.analyzer);
    let result = Command::new(&analyzer)
        .current_dir(&root)
        .arg("analyze")
        .arg("--platform=roblox")
        .arg(format!(
            "--defs={}",
            root.join(&config.definitions).display()
        ))
        .arg("--sourcemap")
        .arg(&temp.0)
        .arg("--formatter=gnu")
        .args(report.files.iter().filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "luau")
        }))
        .output()
        .map_err(|e| format!("cannot run {}: {e}", analyzer.display()))?;
    let out = root.join(&config.out);
    let cache = root.join(&config.cache);
    let mut parsed = 0;
    let mut known_vendor_errors = 0;
    let mut other_errors = 0;
    for stream in [&result.stdout, &result.stderr] {
        for line in String::from_utf8_lossy(stream).lines() {
            if let Some(mut d) = parse_analyzer(line, &root, &out, &cache, !result.status.success())
            {
                let vendor_path = out.join("shared/Mint/vendor/Trove.luau");
                if d["file"]
                    .as_str()
                    .is_some_and(|f| Path::new(f) == vendor_path)
                    && d["line"] == 489
                    && d["code"] == "Luau.TypeError"
                {
                    d["severity"] = json!("warning");
                    d["message"] = json!(
                        "upstream Trove Once type error (unchanged vendor source); see decision D017"
                    );
                    known_vendor_errors += 1;
                }
                let signal_path = out.join("shared/Mint/vendor/SignalPlus.luau");
                if d["file"]
                    .as_str()
                    .is_some_and(|f| Path::new(f) == signal_path)
                    && d["line"].as_u64().is_some_and(|line| {
                        matches!(
                            line,
                            69 | 73
                                | 97
                                | 107
                                | 174
                                | 185
                                | 237
                                | 284
                                | 288
                                | 306
                                | 309
                                | 323
                                | 326
                                | 335
                        )
                    })
                    && d["code"] == "Luau.TypeError"
                {
                    d["severity"] = json!("warning");
                    d["message"] = json!(
                        "upstream SignalPlus type error (unchanged vendor source); see decisions D018 and D021"
                    );
                    known_vendor_errors += 1;
                }
                if d["severity"] == "error" {
                    other_errors += 1;
                }
                diagnostics.push(d);
                parsed += 1;
            }
        }
    }
    render(&diagnostics, json_format);
    if deny_warnings
        && diagnostics
            .iter()
            .any(|diagnostic| diagnostic["severity"] == "warning")
    {
        return Err(String::new());
    }
    if !result.status.success() {
        if parsed == 0 {
            return Err(format!(
                "luau-lsp failed without parseable diagnostics: {}{}",
                String::from_utf8_lossy(&result.stdout),
                String::from_utf8_lossy(&result.stderr)
            ));
        }
        if other_errors != 0 || known_vendor_errors == 0 {
            return Err(String::new());
        }
    }
    if report
        .warnings
        .iter()
        .any(|d| d.severity == Severity::Error)
    {
        return Err(String::new());
    }
    Ok(())
}
