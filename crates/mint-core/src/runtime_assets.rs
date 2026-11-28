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
    collect_with(names, lune, false)
}

/// As [collect], but optionally marks the emitted `Scheduler` module `--!native`.
///
/// `--!native` is a *module* directive, so it must precede the module's own
/// `--!strict` line. It is inserted as its own line after the bundle comment and
/// before the existing directive, leaving the source bytes otherwise untouched.
/// Off by default (D051): Studio measured ~17-26% (release) / ~13% (debug) on
/// S04's dispatch benchmark, and native code costs more to compile per platform.
pub fn collect_with(
    names: &[&str],
    lune: bool,
    native_scheduler: bool,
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
