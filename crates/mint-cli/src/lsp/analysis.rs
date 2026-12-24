//! In-process Luau analysis engine (M3, optional).
//!
//! This is the Rust side of the C ABI wrapper in `cpp/mint_analysis.cpp`,
//! built only with the `internal-luau` feature. It wraps the vendored Luau
//! `Analysis` library (MIT, `vendor/luau`) with a small module resolver that
//! follows Mint's generated module tree through sourcemap-style node paths
//! such as `game/ReplicatedStorage/SharedContent/Classes`.
//!
//! The engine can hold generated modules in memory, update them incrementally,
//! resolve `require(script.Parent.X)` and `require(game:GetService(...).X)`
//! across them, and return Luau type diagnostics for one module. Set
//! `initializationOptions.luauEngine` to `"internal"` in a build with the
//! `internal-luau` feature to use it for type diagnostics instead of the
//! external luau-lsp process; see `docs/LSP.md` and `docs/SANDBOX_PLAN.md`.
use serde_json::Value;
use std::ffi::{CStr, CString, c_char, c_int, c_void};

unsafe extern "C" {
    fn mint_analysis_create(
        definitions_name: *const c_char,
        definitions_source: *const c_char,
        strict: c_int,
        lints: c_int,
        new_solver: c_int,
    ) -> *mut c_void;
    fn mint_analysis_destroy(handle: *mut c_void);
    fn mint_analysis_set_module(
        handle: *mut c_void,
        name: *const c_char,
        source: *const c_char,
        path: *const c_char,
    ) -> c_int;
    fn mint_analysis_remove_module(handle: *mut c_void, name: *const c_char);
    fn mint_analysis_check(handle: *mut c_void, name: *const c_char) -> *mut c_char;
    fn mint_analysis_free(value: *mut c_char);
}

/// One diagnostic from the internal engine, positions 0-based and in UTF-8
/// byte columns of the generated module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub module: String,
    pub start_line: u32,
    pub start_column: u32,
    pub end_line: u32,
    pub end_column: u32,
    /// 1 = error, 2 = warning.
    pub severity: u8,
    pub code: String,
    pub message: String,
}

/// A live Luau `Frontend` and its module map. Not `Sync`: one engine belongs
/// to one worker thread, as the compiler thread owns the current checker.
pub struct Engine {
    raw: *mut c_void,
}

impl Engine {
    /// Create the engine and load the Roblox definitions. Returns `None` when
    /// the definitions file cannot be parsed or typechecked.
    pub fn new(
        definitions_name: &str,
        definitions: &str,
        strict: bool,
        lints: bool,
        new_solver: bool,
    ) -> Option<Self> {
        let name = CString::new(definitions_name).ok()?;
        let source = CString::new(definitions).ok()?;
        let raw = unsafe {
            mint_analysis_create(
                name.as_ptr(),
                source.as_ptr(),
                c_int::from(strict),
                c_int::from(lints),
                c_int::from(new_solver),
            )
        };
        (!raw.is_null()).then_some(Self { raw })
    }

    /// Add or replace one generated module. `path` is the module's node path
    /// in the project tree, for example `game/ServerScriptService/ServerCode/Shop`.
    /// Returns true when the text or path changed.
    pub fn set_module(&self, name: &str, source: &str, path: &str) -> bool {
        let Ok(name) = CString::new(name) else {
            return false;
        };
        let Ok(source) = CString::new(source) else {
            return false;
        };
        let Ok(path) = CString::new(path) else {
            return false;
        };
        unsafe {
            mint_analysis_set_module(self.raw, name.as_ptr(), source.as_ptr(), path.as_ptr()) != 0
        }
    }

    pub fn remove_module(&self, name: &str) {
        if let Ok(name) = CString::new(name) {
            unsafe { mint_analysis_remove_module(self.raw, name.as_ptr()) };
        }
    }

    /// Check one module and return its diagnostics.
    pub fn check(&self, name: &str) -> Vec<Diagnostic> {
        let Ok(name) = CString::new(name) else {
            return Vec::new();
        };
        let raw = unsafe { mint_analysis_check(self.raw, name.as_ptr()) };
        if raw.is_null() {
            return Vec::new();
        }
        let text = unsafe { CStr::from_ptr(raw) }
            .to_string_lossy()
            .into_owned();
        unsafe { mint_analysis_free(raw) };
        parse(&text)
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        unsafe { mint_analysis_destroy(self.raw) };
    }
}

fn parse(text: &str) -> Vec<Diagnostic> {
    let Ok(value) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            Some(Diagnostic {
                module: entry["module"].as_str()?.to_owned(),
                start_line: u32::try_from(entry["startLine"].as_u64()?).ok()?,
                start_column: u32::try_from(entry["startColumn"].as_u64()?).ok()?,
                end_line: u32::try_from(entry["endLine"].as_u64()?).ok()?,
                end_column: u32::try_from(entry["endColumn"].as_u64()?).ok()?,
                severity: u8::try_from(entry["severity"].as_u64()?).ok()?,
                code: entry["code"].as_str()?.to_owned(),
                message: entry["message"].as_str()?.to_owned(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tiny definition file: enough for `script` and `require` to typecheck
    /// without depending on the 850 KB Roblox definitions in a unit test.
    const DEFINITIONS: &str = "declare script: any\ndeclare game: any\ndeclare workspace: any\n";

    #[test]
    fn checks_a_module_and_maps_a_type_error() {
        let engine = Engine::new("@test", DEFINITIONS, true, false, true).expect("engine");
        assert!(engine.set_module(
            "A",
            "local x: number = \"bad\"\nreturn x\n",
            "game/ReplicatedStorage/A",
        ));
        let findings = engine.check("A");
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].module, "A");
        assert_eq!(findings[0].code, "TypeError");
        assert_eq!(findings[0].severity, 1);
        assert_eq!(findings[0].start_line, 0);
        assert!(findings[0].message.contains("number"), "{findings:?}");
    }

    #[test]
    fn resolves_requires_through_node_paths_relative_to_script() {
        let engine = Engine::new("@test", DEFINITIONS, true, false, true).expect("engine");
        engine.set_module(
            "A",
            "local t = { value = 1 }\nreturn t\n",
            "game/ReplicatedStorage/Shared/A",
        );
        engine.set_module(
            "B",
            "local A = require(script.Parent.A)\nlocal x: string = A.value\nreturn x\n",
            "game/ReplicatedStorage/Shared/B",
        );
        let findings = engine.check("B");
        assert!(
            findings
                .iter()
                .any(|finding| finding.start_line == 1 && finding.message.contains("'number'")),
            "cross-module type mismatch must be reported: {findings:?}"
        );
    }

    #[test]
    fn resolves_get_service_paths_and_updates_modules_incrementally() {
        let engine = Engine::new("@test", DEFINITIONS, true, false, true).expect("engine");
        engine.set_module(
            "A",
            "local t = { value = 1 }\nreturn t\n",
            "game/ReplicatedStorage/Shared/A",
        );
        let source = "local S = game:GetService(\"ReplicatedStorage\")\nlocal A = require(S.Shared.A)\nlocal x: string = A.value\nreturn x\n";
        engine.set_module("C", source, "game/ServerScriptService/Code/C");
        let findings = engine.check("C");
        assert!(
            findings
                .iter()
                .any(|finding| finding.start_line == 2 && finding.message.contains("'number'")),
            "{findings:?}"
        );
        // Change A to a string: the error in C goes away on the next check.
        assert!(engine.set_module(
            "A",
            "return { value = \"ok\" }\n",
            "game/ReplicatedStorage/Shared/A"
        ));
        let findings = engine.check("C");
        assert!(
            !findings.iter().any(|finding| finding.start_line == 2),
            "updated dependency must clear the error: {findings:?}"
        );
    }
}
