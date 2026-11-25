use mint_core::invariant::Invariant;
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

/// Version of the `--message-format json` document. Version 1 was a bare array
/// of diagnostics without `certainty`, `applicability` or `causes`; version 2
/// (Round 5 M4, D131) wraps the array and adds those fields.
pub const JSON_SCHEMA_VERSION: u32 = 2;

/// One Mint diagnostic in the JSON form. `fix` is present exactly when the
/// diagnostic is `definite`; otherwise `causes` lists what may be wrong.
pub fn mint_diagnostic(d: &Diagnostic) -> Value {
    let mut value = json!({"code": d.code, "severity": d.severity, "message": d.message, "file": d.file,
        "line": d.span.line, "column": d.span.column, "related": d.related, "generated": false,
        "certainty": d.certainty, "applicability": d.applicability, "causes": d.causes});
    if !d.fix.is_empty() {
        value["fix"] = json!(d.fix);
    }
    if !d.notes.is_empty() {
        value["notes"] = json!(d.notes);
    }
    if let Some(lint) = mint_core::lints::find(d.code) {
        value["lint"] = json!({"name": lint.name, "category": lint.category});
    }
    value
}

/// The whole JSON document for a list of diagnostics.
pub fn json_document(diagnostics: &[Value]) -> String {
    serde_json::to_string(&json!({
        "schema_version": JSON_SCHEMA_VERSION,
        "diagnostics": diagnostics,
    }))
    .invariant("diagnostics serialize")
}

/// `analyzerFlags` from mint.config as luau-lsp arguments. Mint only forwards
/// them; the type checking is luau-lsp's.
fn analyzer_flags(flags: &[(String, String)]) -> Vec<String> {
    flags
        .iter()
        .map(|(name, value)| format!("--flag:{name}={value}"))
        .collect()
}

/// What may be behind an analyzer finding that points into code Mint generated
/// rather than at a line the author wrote.
const GENERATED_CAUSES: [&str; 2] = [
    "a declaration in this class makes the code Mint generates for it fail the Luau type check",
    "a defect in the code Mint generates; if the class looks right, this is Mint's to fix",
];

/// A concrete next step for the Luau messages whose text already says what is
/// wrong. `None` means the message is one this does not recognise, and the
/// caller keeps the generic line -- a wrong specific hint is worse than a vague
/// honest one, so nothing here guesses.
fn luau_fix(code: &str, message: &str) -> Option<String> {
    // "Expected this to be 'string', but got 'number'"
    if let Some(rest) = message.strip_prefix("Expected this to be '")
        && let Some((expected, rest)) = rest.split_once("', but got '")
    {
        let actual = rest.split('\'').next().unwrap_or(rest);
        return Some(format!(
            "the value is '{actual}' but the position expects '{expected}': change the \
             declared type if '{actual}' is right, or the value if '{expected}' is"
        ));
    }
    // "Key 'missing' not found in table 'tbl'"
    if let Some(rest) = message.strip_prefix("Key '")
        && let Some((key, rest)) = rest.split_once("' not found in table '")
    {
        let table = rest.trim_end_matches('\'');
        return Some(format!(
            "the table has no field '{key}': check the spelling, and that '{table}' is \
             typed as the struct you meant (a plain table has no known fields)"
        ));
    }
    // "Cannot add property 'quantity' to table 'Receipt'"
    if let Some(rest) = message.strip_prefix("Cannot add property '")
        && let Some((field, rest)) = rest.split_once("' to table '")
    {
        let table = rest.trim_end_matches('\'');
        return Some(format!(
            "'{table}' has no field '{field}': add it to the struct definition if it \
             belongs there, or remove the assignment (a struct's type has a fixed field set)"
        ));
    }
    // "Unknown global 'x'; consider assigning to it first"
    if let Some(rest) = message.strip_prefix("Unknown global '") {
        let name = rest.split('\'').next().unwrap_or(rest);
        return Some(format!(
            "'{name}' is not defined here: assign it before use, add the missing import, or \
             fix the spelling (a global the engine provides needs a definition file)"
        ));
    }
    // "Unknown type 'x'"
    if let Some(rest) = message.strip_prefix("Unknown type '") {
        let name = rest.split('\'').next().unwrap_or(rest);
        return Some(format!(
            "the type '{name}' is not in scope: declare it in a shared file and import it, or \
             fix the spelling (a Mint @shared struct must be @shared to cross a side)"
        ));
    }
    // "Argument count mismatch. Function 'g' expects 0 arguments, but 2 are specified"
    if message.starts_with("Argument count mismatch") {
        return Some(
            "the call passes a different number of arguments than the function declares: \
             compare the signature with the call site"
                .to_string(),
        );
    }
    let _ = code;
    None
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
    let path = mint_core::paths::canonical(&path).unwrap_or(path);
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
    let code = format!("Luau.{code}");
    let mut diagnostic = json!({"code": code, "severity": if failed && matches!(code.as_str(), "Luau.TypeError" | "Luau.SyntaxError" | "Luau.ParseError") { "error" } else { "warning" },
        "message": message, "file": mint_core::paths::display_path(&source), "line": source_line,
        "column": source_column, "generated": generated});
    // luau-lsp does the type checking (D123); Mint only maps the position. A
    // finding on a line the author wrote is the analyzer's own verdict, and a
    // fix is added only for the messages `luau_fix` recognises. A finding in
    // generated code has no line of the author's to point at, so Mint does not
    // know whose mistake it is and offers causes instead of a fix.
    if generated {
        diagnostic["certainty"] = json!("probable");
        diagnostic["applicability"] = json!("none");
        diagnostic["causes"] = json!(GENERATED_CAUSES);
    } else {
        diagnostic["certainty"] = json!("definite");
        diagnostic["causes"] = json!([]);
        match luau_fix(&code, message) {
            Some(fix) => {
                diagnostic["fix"] = json!(fix);
                diagnostic["applicability"] = json!("maybe_incorrect");
            }
            None => diagnostic["applicability"] = json!("none"),
        }
    }
    Some(diagnostic)
}

fn render(diagnostics: &[Value], json_format: bool) {
    if json_format {
        println!("{}", json_document(diagnostics));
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
                && let Ok(source) = mint_core::paths::read_text(Path::new(file))
                && let Some(text) = source.lines().nth(line.saturating_sub(1) as usize)
            {
                let indent: String = text
                    .chars()
                    .take(column.saturating_sub(1) as usize)
                    .map(|ch| if ch == '\t' { '\t' } else { ' ' })
                    .collect();
                eprintln!("  {text}\n  {indent}^");
            }
            // A fix is printed only when there is one. Otherwise the possible
            // causes are listed, and nothing is said that reads as an order.
            if let Some(fix) = d.get("fix").and_then(Value::as_str) {
                eprintln!("fix: {fix}");
            } else if let Some(causes) = d.get("causes").and_then(Value::as_array)
                && !causes.is_empty()
            {
                eprintln!("possible causes (check which applies):");
                for cause in causes.iter().filter_map(Value::as_str) {
                    eprintln!("  - {cause}");
                }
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

/// Removes byte-identical diagnostics, keeping the first of each.
///
/// luau-lsp reports one diagnostic more than once for a single file, and how
/// many times tracks how many other files it analysed -- a full build produced
/// three identical lines for one error. The repeats carry no information, and
/// leaving them in makes a one-error build look like a three-error one.
fn drop_duplicates(diagnostics: &mut Vec<Value>) {
    let mut seen = std::collections::HashSet::new();
    diagnostics.retain(|d| {
        seen.insert((
            d["file"].as_str().unwrap_or("").to_owned(),
            d["line"].as_u64().unwrap_or(0),
            d["column"].as_u64().unwrap_or(0),
            d["code"].as_str().unwrap_or("").to_owned(),
            d["message"].as_str().unwrap_or("").to_owned(),
        ))
    });
}

pub fn run(root: &Path, json_format: bool, deny_warnings: bool) -> Result<(), String> {
    let root = mint_core::paths::canonical(root).map_err(|e| format!("{}: {e}", root.display()))?;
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
            mint_core::paths::display_path(&root.join(&config.definitions))
        ))
        .args(analyzer_flags(&config.analyzer_flags))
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
                    if let Some(fields) = d.as_object_mut() {
                        // Unchanged vendor source: there is nothing for the
                        // author to fix.
                        fields.remove("fix");
                    }
                    d["applicability"] = json!("none");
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
                    if let Some(fields) = d.as_object_mut() {
                        // Unchanged vendor source: there is nothing for the
                        // author to fix.
                        fields.remove("fix");
                    }
                    d["applicability"] = json!("none");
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
    drop_duplicates(&mut diagnostics);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_type_mismatch_says_which_way_to_change_it() {
        // The exact wording luau-lsp produces; both halves are quoted back so the
        // reader can tell the declared type from the value without re-reading the
        // message above.
        let fix = luau_fix(
            "Luau.TypeError",
            "Expected this to be '\"Armour\" | \"Consumable\" | \"Weapon\"', but got 'Receipt'; none of the union options are compatible",
        )
        .expect("a type mismatch gets a specific fix");
        assert!(fix.contains("'Receipt'"), "{fix}");
        assert!(fix.contains("declared type"), "{fix}");
    }

    #[test]
    fn a_missing_key_names_the_key_and_the_table() {
        let fix = luau_fix("Luau.TypeError", "Key 'missing' not found in table 'tbl'")
            .expect("a missing key gets a specific fix");
        assert!(fix.contains("'missing'"), "{fix}");
        assert!(fix.contains("'tbl'"), "{fix}");
    }

    #[test]
    fn adding_an_undeclared_property_names_the_struct_and_the_field() {
        // The wording Luau uses when you assign a field a struct does not
        // declare. Confirmed against a real build rather than guessed: this is
        // the second break S32 asks the owner to make.
        let fix = luau_fix(
            "Luau.TypeError",
            "Cannot add property 'quantity' to table 'Receipt'",
        )
        .expect("an undeclared property gets a specific fix");
        // Both halves of the message are named: which field, and which struct.
        assert!(fix.contains("'quantity'"), "{fix}");
        assert!(fix.contains("'Receipt'"), "{fix}");
        assert!(fix.contains("struct definition"), "{fix}");
    }

    #[test]
    fn an_unknown_global_and_type_are_told_apart() {
        let global = luau_fix(
            "Luau.TypeError",
            "Unknown global 'foo'; consider assigning to it first",
        )
        .expect("unknown global");
        assert!(global.contains("'foo'"), "{global}");
        let ty = luau_fix("Luau.TypeError", "Unknown type 'Foo'").expect("unknown type");
        assert!(ty.contains("'Foo'"), "{ty}");
        // Each names its own cause: assigning for a value, importing for a type.
        assert!(global.contains("assign"), "{global}");
        assert!(ty.contains("import"), "{ty}");
    }

    #[test]
    fn an_unrecognised_message_gets_no_fix_rather_than_a_guess() {
        // The vendor warnings are rewritten to a sentence this cannot parse, and
        // that is fine: the generic line is honest, a fabricated hint is not.
        assert!(luau_fix("Luau.TypeError", "upstream SignalPlus type error (unchanged vendor source); see decisions D018 and D021").is_none());
        assert!(luau_fix("Luau.LocalUnused", "Variable 'x' is never used").is_none());
    }

    #[test]
    fn identical_diagnostics_collapse_but_distinct_ones_do_not() {
        // luau-lsp repeats a diagnostic once per other file it analyzed; those
        // repeats are byte-identical after mapping, so the message is part of the
        // identity and a same-line diagnostic with different text survives.
        let diagnostics = vec![
            json!({"file": "a.mint", "line": 1, "column": 2, "code": "Luau.TypeError", "message": "x"}),
            json!({"file": "a.mint", "line": 1, "column": 2, "code": "Luau.TypeError", "message": "x"}),
            json!({"file": "a.mint", "line": 1, "column": 2, "code": "Luau.TypeError", "message": "y"}),
            json!({"file": "b.mint", "line": 1, "column": 2, "code": "Luau.TypeError", "message": "x"}),
        ];
        let mut kept = diagnostics.clone();
        drop_duplicates(&mut kept);
        assert_eq!(kept.len(), 3, "one duplicate removed, three distinct kept");
        assert_eq!(kept[0]["message"], json!("x"), "the first of a run is kept");
    }
}
