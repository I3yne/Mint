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
    fn mint_analysis_hover(
        handle: *mut c_void,
        name: *const c_char,
        line: c_int,
        column: c_int,
    ) -> *mut c_char;
    fn mint_analysis_definition(
        handle: *mut c_void,
        name: *const c_char,
        line: c_int,
        column: c_int,
    ) -> *mut c_char;
    fn mint_analysis_references(
        handle: *mut c_void,
        name: *const c_char,
        line: c_int,
        column: c_int,
    ) -> *mut c_char;
    fn mint_analysis_member_references(
        handle: *mut c_void,
        name: *const c_char,
        line: c_int,
        column: c_int,
    ) -> *mut c_char;
    fn mint_analysis_class_member_references(
        handle: *mut c_void,
        owner: *const c_char,
        member: *const c_char,
    ) -> *mut c_char;
    fn mint_analysis_completion(
        handle: *mut c_void,
        name: *const c_char,
        line: c_int,
        column: c_int,
    ) -> *mut c_char;
    fn mint_analysis_signature_help(
        handle: *mut c_void,
        name: *const c_char,
        line: c_int,
        column: c_int,
    ) -> *mut c_char;
    fn mint_analysis_inlay_hints(handle: *mut c_void, name: *const c_char) -> *mut c_char;
    fn mint_analysis_free(value: *mut c_char);
}

/// Module name under which the engine loads the definitions file. Definition
/// targets inside that file are returned with this module name.
pub const DEFINITIONS_MODULE: &str = "@roblox";

/// A range in a generated module: 0-based lines and UTF-8 byte columns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeneratedRange {
    pub start_line: u32,
    pub start_column: u32,
    pub end_line: u32,
    pub end_column: u32,
}

impl GeneratedRange {
    fn from_json(value: &Value) -> Option<Self> {
        Some(Self {
            start_line: u32::try_from(value["startLine"].as_u64()?).ok()?,
            start_column: u32::try_from(value["startColumn"].as_u64()?).ok()?,
            end_line: u32::try_from(value["endLine"].as_u64()?).ok()?,
            end_column: u32::try_from(value["endColumn"].as_u64()?).ok()?,
        })
    }
}

/// One go-to-definition target from the engine: a generated module (or
/// [`DEFINITIONS_MODULE`] for the definitions file), a range in it, and the
/// owning type's name when the target is a member.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Definition {
    pub module: String,
    pub range: GeneratedRange,
    pub owner: String,
}

/// What the engine knows about a position: the Luau type text and, when the
/// position is on an expression, its range in the generated module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hover {
    pub type_text: String,
    pub range: Option<GeneratedRange>,
}

/// One generated range in a module, for references across modules.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemberReference {
    pub module: String,
    pub range: GeneratedRange,
}

/// References of a member declared in a project module across all loaded
/// modules; `owner` is the owning table type's name when it has one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemberReferences {
    pub owner: String,
    pub ranges: Vec<MemberReference>,
}

/// One completion entry from the Luau autocomplete engine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompletionEntry {
    pub label: String,
    pub kind: String,
    pub insert_text: String,
    pub detail: String,
    pub deprecated: bool,
}

fn take(raw: *mut c_char) -> String {
    if raw.is_null() {
        return String::new();
    }
    let text = unsafe { CStr::from_ptr(raw) }
        .to_string_lossy()
        .into_owned();
    unsafe { mint_analysis_free(raw) };
    text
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
        parse(&take(raw))
    }

    /// The type at a generated position (`line` 0-based, `column` a UTF-8 byte
    /// offset).
    pub fn hover(&self, name: &str, line: u32, column: u32) -> Option<Hover> {
        let name = CString::new(name).ok()?;
        let raw = unsafe {
            mint_analysis_hover(
                self.raw,
                name.as_ptr(),
                c_int::try_from(line).ok()?,
                c_int::try_from(column).ok()?,
            )
        };
        let value: Value = serde_json::from_str(&take(raw)).ok()?;
        let type_text = value["type"].as_str()?.to_owned();
        let range = value.get("range").and_then(GeneratedRange::from_json);
        Some(Hover { type_text, range })
    }

    /// Go-to-definition targets of the symbol at a generated position, in this
    /// module, another loaded module, or the definitions file.
    pub fn definition(&self, name: &str, line: u32, column: u32) -> Vec<Definition> {
        let Ok(name) = CString::new(name) else {
            return Vec::new();
        };
        let Ok(line) = c_int::try_from(line) else {
            return Vec::new();
        };
        let Ok(column) = c_int::try_from(column) else {
            return Vec::new();
        };
        let raw = unsafe { mint_analysis_definition(self.raw, name.as_ptr(), line, column) };
        let Ok(value) = serde_json::from_str::<Value>(&take(raw)) else {
            return Vec::new();
        };
        value
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|entry| {
                Some(Definition {
                    module: entry["module"].as_str()?.to_owned(),
                    range: GeneratedRange::from_json(entry)?,
                    owner: entry["owner"].as_str().unwrap_or("").to_owned(),
                })
            })
            .collect()
    }

    /// Generated ranges of the local variable or parameter at a generated
    /// position: its declaration first, then its uses in order. Empty for
    /// anything else (members and globals are not handled yet).
    pub fn references(&self, name: &str, line: u32, column: u32) -> Vec<GeneratedRange> {
        let Ok(name) = CString::new(name) else {
            return Vec::new();
        };
        let Ok(line) = c_int::try_from(line) else {
            return Vec::new();
        };
        let Ok(column) = c_int::try_from(column) else {
            return Vec::new();
        };
        let raw = unsafe { mint_analysis_references(self.raw, name.as_ptr(), line, column) };
        let Ok(value) = serde_json::from_str::<Value>(&take(raw)) else {
            return Vec::new();
        };
        value
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(GeneratedRange::from_json)
            .collect()
    }

    /// References of a member declared in a project module, across every
    /// loaded module. The declaration is first, then the uses in order.
    pub fn member_references(
        &self,
        name: &str,
        line: u32,
        column: u32,
    ) -> Option<MemberReferences> {
        let name = CString::new(name).ok()?;
        let raw = unsafe {
            mint_analysis_member_references(
                self.raw,
                name.as_ptr(),
                c_int::try_from(line).ok()?,
                c_int::try_from(column).ok()?,
            )
        };
        parse_member_references(&take(raw))
    }

    /// Uses of a class member by owning class name, across every loaded
    /// module, for a cursor on the member's declaration line. There is no
    /// declaration range in the result; the caller has it from the schema.
    pub fn class_member_references(&self, owner: &str, member: &str) -> Option<MemberReferences> {
        let owner = CString::new(owner).ok()?;
        let member = CString::new(member).ok()?;
        let raw = unsafe {
            mint_analysis_class_member_references(self.raw, owner.as_ptr(), member.as_ptr())
        };
        parse_member_references(&take(raw))
    }

    /// Completion entries at a generated position.
    pub fn completion(&self, name: &str, line: u32, column: u32) -> Vec<CompletionEntry> {
        let Ok(name) = CString::new(name) else {
            return Vec::new();
        };
        let Ok(line) = c_int::try_from(line) else {
            return Vec::new();
        };
        let Ok(column) = c_int::try_from(column) else {
            return Vec::new();
        };
        let raw = unsafe { mint_analysis_completion(self.raw, name.as_ptr(), line, column) };
        let Ok(value) = serde_json::from_str::<Value>(&take(raw)) else {
            return Vec::new();
        };
        value
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|entry| {
                Some(CompletionEntry {
                    label: entry["label"].as_str()?.to_owned(),
                    kind: entry["kind"].as_str()?.to_owned(),
                    insert_text: entry["insertText"].as_str()?.to_owned(),
                    detail: entry["type"].as_str().unwrap_or("").to_owned(),
                    deprecated: entry["deprecated"].as_bool().unwrap_or(false),
                })
            })
            .collect()
    }

    /// Inlay hints Luau can give for a module, in LSP hint shape with
    /// generated positions (0-based line, UTF-8 byte column).
    pub fn inlay_hints(&self, name: &str) -> Value {
        let Ok(name) = CString::new(name) else {
            return Value::Array(Vec::new());
        };
        let raw = unsafe { mint_analysis_inlay_hints(self.raw, name.as_ptr()) };
        serde_json::from_str(&take(raw)).unwrap_or_else(|_| Value::Array(Vec::new()))
    }

    /// Signature help at a generated position, already in LSP shape. `None`
    /// when no call with a known signature is open there.
    pub fn signature_help(&self, name: &str, line: u32, column: u32) -> Option<Value> {
        let name = CString::new(name).ok()?;
        let raw = unsafe {
            mint_analysis_signature_help(
                self.raw,
                name.as_ptr(),
                c_int::try_from(line).ok()?,
                c_int::try_from(column).ok()?,
            )
        };
        let value: Value = serde_json::from_str(&take(raw)).ok()?;
        (!value.is_null()).then_some(value)
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        unsafe { mint_analysis_destroy(self.raw) };
    }
}

fn parse_member_references(text: &str) -> Option<MemberReferences> {
    let value: Value = serde_json::from_str(text).ok()?;
    if value.is_null() {
        return None;
    }
    let owner = value["owner"].as_str().unwrap_or("").to_owned();
    let ranges = value["ranges"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            Some(MemberReference {
                module: entry["module"].as_str()?.to_owned(),
                range: GeneratedRange::from_json(entry)?,
            })
        })
        .collect();
    Some(MemberReferences { owner, ranges })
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

    fn at(source: &str, needle: &str, offset: usize) -> (u32, u32) {
        source
            .lines()
            .enumerate()
            .find(|(_, line)| line.contains(needle))
            .map(|(index, line)| {
                (
                    u32::try_from(index).unwrap(),
                    u32::try_from(line.find(needle).unwrap() + offset).unwrap(),
                )
            })
            .expect("needle in source")
    }

    #[test]
    fn hovers_types_and_finds_local_definitions() {
        let engine = Engine::new("@test", DEFINITIONS, true, false, true).expect("engine");
        let source = "local point = { x = 10, y = 20 }\n".to_owned()
            + "local n: number = point.x\n"
            + "local function twice(v: number): number\n"
            + "    return v * 2\n"
            + "end\n"
            + "return twice(n)\n";
        engine.set_module("A", &source, "game/ReplicatedStorage/A");
        let (line, column) = at(&source, "point.x", 6);
        let hover = engine.hover("A", line, column).expect("hover on x");
        assert_eq!(hover.type_text, "number");
        let range = hover.range.expect("range");
        assert_eq!((range.start_line, range.start_column), (line, column));
        let (line, column) = at(&source, "twice(n)", 0);
        let hover = engine.hover("A", line, column).expect("hover on twice");
        assert!(hover.type_text.contains("number"), "{}", hover.type_text);
        let (line, column) = at(&source, "point.x", 0);
        let definitions = engine.definition("A", line, column);
        let first = definitions.first().expect("definition of point");
        assert_eq!(first.module, "A");
        assert_eq!(
            (first.range.start_line, first.range.start_column),
            at(&source, "point =", 0)
        );
        assert_eq!(first.range.end_line, 0);
        assert_eq!(first.range.end_column, 11);
        let (line, column) = at(&source, "point.x", 6);
        let member = engine.definition("A", line, column);
        let member = member.first().expect("definition of the table member");
        assert_eq!(member.module, "A");
        assert_eq!(
            (member.range.start_line, member.range.start_column),
            at(&source, "x = 10", 0)
        );
    }

    #[test]
    fn finds_definitions_in_other_modules_and_the_definitions_file() {
        const DEFS: &str = "declare script: any\ndeclare game: any\ndeclare workspace: any\ndeclare Bag: { capacity: number }\n";
        let engine = Engine::new(DEFINITIONS_MODULE, DEFS, true, false, true).expect("engine");
        let a = "local t = { value = 1 }\nfunction t.grow(n: number)\n    t.value += n\nend\nreturn t\n";
        let b = "local A = require(script.Parent.A)\nlocal x = A.value\nA.grow(2)\nlocal y = Bag.capacity\nreturn x + y\n";
        engine.set_module("A", a, "game/ReplicatedStorage/Shared/A");
        engine.set_module("B", b, "game/ReplicatedStorage/Shared/B");
        let (line, column) = at(b, "A.value", 2);
        let found = engine.definition("B", line, column);
        let first = found.first().expect("definition of A.value");
        assert_eq!(first.module, "A", "{first:?}");
        assert_eq!(first.range.start_line, 0, "{first:?}");
        assert_eq!(first.range.start_column, 12, "{first:?}");
        let (line, column) = at(b, "A.grow(2)", 2);
        let found = engine.definition("B", line, column);
        let first = found.first().expect("definition of A.grow");
        assert_eq!(first.module, "A", "{first:?}");
        assert_eq!(first.range.start_line, 1, "{first:?}");
        let (line, column) = at(b, "Bag.capacity", 4);
        let found = engine.definition("B", line, column);
        let first = found.first().expect("definition of Bag.capacity");
        assert_eq!(first.module, DEFINITIONS_MODULE, "{first:?}");
        assert_eq!(
            (first.range.start_line, first.range.start_column),
            (3, 15),
            "{first:?}"
        );
    }

    #[test]
    fn finds_local_and_parameter_references() {
        let engine = Engine::new("@test", DEFINITIONS, true, false, true).expect("engine");
        let source = "local x = 1\n".to_owned()
            + "local function add(v: number): number\n"
            + "    return v + x\n"
            + "end\n"
            + "local y = add(x)\n"
            + "return y\n";
        engine.set_module("A", &source, "game/ReplicatedStorage/A");
        let (line, column) = at(&source, "v + x", 4);
        let refs = engine.references("A", line, column);
        assert_eq!(refs.len(), 3, "{refs:?}");
        assert_eq!(
            (refs[0].start_line, refs[0].start_column, refs[0].end_column),
            (0, 6, 7)
        );
        assert_eq!((refs[1].start_line, refs[2].start_line), (2, 4));
        let (line, column) = at(&source, "v + x", 0);
        let refs = engine.references("A", line, column);
        assert_eq!(refs.len(), 2, "{refs:?}");
        assert_eq!(refs[0].start_line, 1);
        assert_eq!(refs[1].start_line, 2);
    }

    #[test]
    fn completes_members_at_a_position_and_gives_signatures() {
        let engine = Engine::new("@test", DEFINITIONS, true, false, true).expect("engine");
        let source = "local function heal(amount: number, label: string): boolean\n".to_owned()
            + "    return true\n"
            + "end\n"
            + "local point = { x = 10, y = 20 }\n"
            + "local value = point.x\n"
            + "heal(1, \"a\")\n"
            + "return value\n";
        engine.set_module("A", &source, "game/ReplicatedStorage/A");
        let (line, column) = at(&source, "point.x", 6);
        let entries = engine.completion("A", line, column);
        let labels: Vec<&str> = entries.iter().map(|entry| entry.label.as_str()).collect();
        assert!(labels.contains(&"x"), "{labels:?}");
        assert!(labels.contains(&"y"), "{labels:?}");
        let x = entries.iter().find(|entry| entry.label == "x").unwrap();
        assert_eq!(x.kind, "property");
        assert_eq!(x.detail, "number");
        let (line, column) = at(&source, "heal(1,", 7);
        let help = engine
            .signature_help("A", line, column)
            .expect("signature help");
        assert_eq!(help["activeParameter"], 1);
        let label = help["signatures"][0]["label"].as_str().unwrap();
        assert!(label.contains("heal"), "{label}");
        assert!(label.contains("amount: number"), "{label}");
        assert!(label.contains("label: string"), "{label}");
        assert_eq!(
            help["signatures"][0]["parameters"]
                .as_array()
                .unwrap()
                .len(),
            2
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
