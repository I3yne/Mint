//! Runtime dependency closure. Sources are bundled into the compiler so `mint`
//! can build projects outside the compiler checkout; vendor bytes are unchanged.
use crate::diagnostics::{Diagnostic, Diagnostics, Result, Span};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const MANIFEST: &str = include_str!("../../../runtime/manifest.json");
fn source(name: &str) -> Option<&'static str> {
    Some(match name {
        "Services" => include_str!("../../../runtime/Services.luau"),
        "Scheduler" => include_str!("../../../runtime/Scheduler.luau"),
        "Pool" => include_str!("../../../runtime/Pool.luau"),
        "Timer" => include_str!("../../../runtime/Timer.luau"),
        "Spring" => include_str!("../../../runtime/Spring.luau"),
        "TweenHelper" => include_str!("../../../runtime/TweenHelper.luau"),
        "TableUtil" => include_str!("../../../runtime/TableUtil.luau"),
        "Mint" => include_str!("../../../runtime/Mint.luau"),
        "Object" => include_str!("../../../runtime/Object.luau"),
        "Maid" => include_str!("../../../runtime/Maid.luau"),
        "Signal" => include_str!("../../../runtime/Signal.luau"),
        "Net" => include_str!("../../../runtime/Net.luau"),
        "Replication" => include_str!("../../../runtime/Replication.luau"),
        "Binding" => include_str!("../../../runtime/Binding.luau"),
        "Explain" => include_str!("../../../runtime/Explain.luau"),
        "vendor/Trove" => include_str!("../../../vendor/trove/init.luau"),
        "vendor/SignalPlus" => include_str!("../../../vendor/signalplus/source/init.luau"),
        _ => return None,
    })
}
fn error(name: &str) -> Diagnostics {
    Diagnostic::error(
        "MINT9001",
        Path::new("runtime/manifest.json"),
        "",
        Span::new("", 0, 0),
        format!("missing or invalid runtime module '{name}'"),
        "restore the runtime and vendor sources or reinstall Mint",
    )
    .into()
}
/// Resolve transitive dependencies; paths are relative to out/shared/Mint.
pub fn collect(names: &[&str], lune: bool) -> Result<Vec<(String, Vec<u8>)>> {
    collect_with(names, lune, false, false)
}

/// The end of the one line in a runtime module that a debug build rewrites so
/// the module reports the errors it catches through `Mint/Explain` (D163).
pub const EXPLAIN_HOOK: &str = "-- [mint:explain-hook]";

/// Replace the hook line of `content` by a require of `Explain`. A module
/// without the line is returned unchanged.
fn hook_explain(content: &str, lune: bool) -> String {
    let require = if lune {
        "require(\"./Explain\")"
    } else {
        "require(script.Parent.Explain)"
    };
    let mut out = String::with_capacity(content.len());
    for line in content.split_inclusive('\n') {
        let text = line.trim_end_matches(['\r', '\n']);
        if text.starts_with("local caught") && text.ends_with(EXPLAIN_HOOK) {
            out.push_str(&format!("local caught = {require}.caught {EXPLAIN_HOOK}\n"));
        } else {
            out.push_str(line);
        }
    }
    out
}

/// As [collect], but optionally marks the emitted `Scheduler` module `--!native`.
///
/// `--!native` is a *module* directive, so it must precede the module's own
/// `--!strict` line. It is inserted as its own line after the bundle comment and
/// before the existing directive, leaving the source bytes otherwise untouched.
/// Off by default (D051): Studio measured ~17-26% (release) / ~13% (debug) on
/// S04's dispatch benchmark, and native code costs more to compile per platform.
///
/// `explain` is true in a debug build: every module that has the hook line
/// ([EXPLAIN_HOOK]) gets it replaced by a require of `Explain`, which must then
/// be among `names`. In a release build the line stays as written and reports
/// nothing.
pub fn collect_with(
    names: &[&str],
    lune: bool,
    native_scheduler: bool,
    explain: bool,
) -> Result<Vec<(String, Vec<u8>)>> {
    let manifest: serde_json::Value =
        serde_json::from_str(MANIFEST).map_err(|_| error("manifest"))?;
    if manifest["version"] != 1 {
        return Err(error("manifest version"));
    }
    let modules = manifest["modules"]
        .as_object()
        .ok_or_else(|| error("manifest modules"))?;
    let mut pending: Vec<_> = names.iter().map(|name| (*name).to_owned()).collect();
    let mut seen = BTreeSet::new();
    let mut files = BTreeMap::new();
    while let Some(name) = pending.pop() {
        if !seen.insert(name.clone()) {
            continue;
        }
        let entry = modules.get(&name).ok_or_else(|| error(&name))?;
        let dependencies = entry["dependencies"]
            .as_array()
            .ok_or_else(|| error(&name))?;
        for dep in dependencies {
            pending.push(dep.as_str().ok_or_else(|| error(&name))?.to_owned());
        }
        // `include_str!` bakes in whatever the checkout had. `.gitattributes`
        // pins the runtime sources to LF, but a clone made before that existed
        // keeps CRLF in its working tree -- and then every generated project gets
        // runtime modules with CRLF, and the `require` rewrites below stop
        // matching (they are literal substrings of one line, so a trailing `\r`
        // is harmless for them, but a file whose every line ends in CR would ship
        // a `\r` into Studio). Normalise once, here, so output never depends on
        // how the compiler checkout looked.
        let raw = source(&name).ok_or_else(|| error(&name))?;
        let mut content = crate::paths::normalise_text(raw);
        if lune && name == "Mint" {
            content = content.replace("require(script.Parent.Signal)", "require(\"./Signal\")");
        }
        if lune && matches!(name.as_str(), "Scheduler" | "Timer" | "TweenHelper") {
            content = content.replace("require(script.Parent.Services)", "require(\"./Services\")");
        }
        if lune && name == "Maid" {
            content = content.replace(
                "require(script.Parent.vendor.Trove)",
                "require(\"./vendor/Trove\")",
            );
        }
        if lune && name == "Signal" {
            content = content.replace(
                "require(script.Parent.vendor.SignalPlus)",
                "require(\"./vendor/SignalPlus\")",
            );
        }
        if lune && name == "Replication" {
            // `Replication` now creates the generated facades' class signals, so it
            // joins the closure that needs `Signal` -- and under Lune every
            // `script.Parent` has to become a relative path. Without this the
            // module loads and `Signal` is a plain require of a Lua path that does
            // not exist yet, so `Signal.new()` is a nil call at the first facade.
            content = content.replace("require(script.Parent.Signal)", "require(\"./Signal\")");
        }
        if explain && name != "Explain" {
            content = hook_explain(&content, lune);
        }
        if native_scheduler && name == "Scheduler" && !content.contains("--!native") {
            // The module starts with a bundle comment then `--!strict`. Native has
            // to be the first directive, so put it immediately before `--!strict`.
            content = content.replacen("--!strict", "--!native\n--!strict", 1);
        }
        files.insert(format!("{name}.luau"), content.into_bytes());
        if name == "vendor/Trove" {
            files.insert(
                "vendor/LICENSE-Trove.txt".into(),
                include_bytes!("../../../vendor/trove/LICENSE.md").to_vec(),
            );
        }
        if name == "vendor/SignalPlus" {
            files.insert(
                "vendor/LICENSE-SignalPlus.txt".into(),
                include_bytes!("../../../vendor/signalplus/LICENSE").to_vec(),
            );
        }
    }
    Ok(files.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_debug_build_turns_the_hook_line_into_a_require_and_release_keeps_it() {
        let hooked = ["Scheduler", "Mint", "Net", "Binding"];
        for lune in [false, true] {
            let release: BTreeMap<_, _> = collect_with(&hooked, lune, false, false)
                .unwrap()
                .into_iter()
                .collect();
            let mut names = hooked.to_vec();
            names.push("Explain");
            let debug: BTreeMap<_, _> = collect_with(&names, lune, false, true)
                .unwrap()
                .into_iter()
                .collect();
            let require = if lune {
                "local caught = require(\"./Explain\").caught -- [mint:explain-hook]\n"
            } else {
                "local caught = require(script.Parent.Explain).caught -- [mint:explain-hook]\n"
            };
            for name in hooked {
                let file = format!("{name}.luau");
                let release = String::from_utf8(release[&file].clone()).unwrap();
                let debug = String::from_utf8(debug[&file].clone()).unwrap();
                // Release: the line as written, which reports nothing, and no
                // require of the engine.
                assert_eq!(release.matches(EXPLAIN_HOOK).count(), 1, "{name}");
                assert!(
                    release.contains("= function() return false end -- [mint:explain-hook]\n"),
                    "{name}"
                );
                assert!(!release.contains("Explain\")") && !release.contains("Parent.Explain"));
                // Debug: that one line differs, nothing else.
                assert_eq!(debug.matches(require).count(), 1, "{name}");
                let differing: Vec<_> = release
                    .lines()
                    .zip(debug.lines())
                    .filter(|(a, b)| a != b)
                    .collect();
                assert_eq!(differing.len(), 1, "{name}: {differing:?}");
                assert_eq!(release.lines().count(), debug.lines().count(), "{name}");
            }
            // The engine itself has no hook line.
            let engine = String::from_utf8(debug["Explain.luau"].clone()).unwrap();
            assert!(!engine.contains(EXPLAIN_HOOK));
        }
    }
    #[test]
    fn dependency_closure_is_minimal_and_preserves_vendors() {
        assert!(collect(&[], false).unwrap().is_empty());
        let files = collect(&["Maid", "Maid", "Signal"], true).unwrap();
        let files: BTreeMap<_, _> = files.into_iter().collect();
        assert_eq!(files.len(), 6);
        assert_eq!(
            files["vendor/Trove.luau"],
            include_bytes!("../../../vendor/trove/init.luau")
        );
        assert_eq!(
            files["vendor/SignalPlus.luau"],
            include_bytes!("../../../vendor/signalplus/source/init.luau")
        );
        assert!(
            String::from_utf8_lossy(&files["Maid.luau"]).contains("require(\"./vendor/Trove\")")
        );
        let scheduler: BTreeMap<_, _> =
            collect(&["Scheduler"], true).unwrap().into_iter().collect();
        assert_eq!(scheduler.len(), 2);
        assert!(
            String::from_utf8_lossy(&scheduler["Scheduler.luau"])
                .contains("require(\"./Services\")")
        );
        assert!(collect(&["missing"], false).is_err());
    }
}
