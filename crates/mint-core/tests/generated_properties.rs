//! Property tests over *generated* `.mint` projects (Round 5 M7.2).
//!
//! `robustness.rs` checks the same properties on the checked-in projects and
//! fuzzes by mutation. This file writes new, valid projects from a grammar, so
//! the properties are tested on input no person wrote.
//!
//! There is no `proptest`: the development sandbox cannot reach crates.io, so
//! the generator is a small deterministic PRNG and there is no shrinking. A
//! failure prints the seed and case number and keeps the failing project on
//! disk; `MINT_PROP_SEED=<seed> MINT_PROP_CASES=<n>` replays it.
//!
//! Each generated project must:
//! 1. **Build.** The generator only writes valid Mint, so any error is a bug in
//!    the compiler (or in the generator).
//! 2. **Re-parse.** Every generated `.luau` parses with `full_moon`.
//! 3. **Keep its lines.** Each statement carries a unique marker string. The
//!    marker must appear, unchanged, on the same line of the output as in the
//!    source, and the output is never shorter than the source.
//! 4. **Round-trip through the source map.** Looking up a marker's output
//!    position gives its source line and column, and every output line maps to
//!    a line that exists in the source.
//! 5. **Be idempotent.** A second build writes nothing and changes no byte.
//! 6. **Be deterministic.** The same project in another directory gives the
//!    same bytes.

use std::{
    collections::BTreeMap,
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

use mint_core::build::{BuildTarget, build_report};

static NEXT: AtomicUsize = AtomicUsize::new(0);

const CONFIG: &str = "src = src\nout = out\nproject = default.project.json\ncache = .mint\ndefaultSide = shared\nbootstrap = false\n";
const PROJECT: &str = r#"{"name":"G","tree":{"$className":"DataModel","ReplicatedStorage":{"Shared":{"$path":"out/shared"}},"ServerScriptService":{"Server":{"$path":"out/server"}},"StarterPlayer":{"StarterPlayerScripts":{"Client":{"$path":"out/client"}}}}}"#;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        // xorshift64*: deterministic, no dependency.
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next() % n as u64) as usize
        }
    }
    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

fn env_number(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

// ---------------------------------------------------------------------------
// Generator
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Number,
    Text,
    Flag,
    List,
    Maybe,
    Mode,
}

#[derive(Clone)]
struct Member {
    name: String,
    kind: Kind,
    is_static: bool,
    /// A private member is not visible in a child class.
    is_private: bool,
    /// An `@ready` field may not be used in `_init` (MINT0501).
    is_ready: bool,
}

#[derive(Clone)]
struct Method {
    name: String,
    /// Parameter kinds; a call passes one expression of each kind.
    params: Vec<Kind>,
    returns: Option<Kind>,
    is_static: bool,
    is_private: bool,
}

/// What a class offers to code that uses it (its own and inherited members).
#[derive(Clone, Default)]
struct Shape {
    name: String,
    members: Vec<Member>,
    methods: Vec<Method>,
    signals: Vec<String>,
    constant: Option<String>,
    has_parent: bool,
    takes_init_argument: bool,
}

/// One generated source file and where each marker is.
struct Source {
    name: String,
    text: String,
    /// `(marker literal, 1-based line, 1-based character column)`.
    markers: Vec<(String, usize, usize)>,
    lines: usize,
}

/// Text that looks like code but sits inside a string or comment, so the
/// compiler must copy it untouched.
const TRAPS: &[&str] = &[
    "end",
    "func Trap()",
    "self.hp = 1",
    "-- not a comment",
    "className Other",
    "var x: number = 1",
    "then else elseif",
    "caf\u{e9} \u{4e16}\u{754c}",
    "\u{1f600} wide",
    "a\\tb\\n",
    "100% {braces} [brackets]",
    "match case",
    "super.Up()",
    "quote \\\" inside",
    "--[[ still text",
    "on Heartbeat(dt)",
];

/// Member names start with a word the language gives a meaning to. A line
/// such as `matchA2 += 1` or `caseA0()` must not be read as that keyword.
const STEMS: &[&str] = &[
    "end",
    "func",
    "self",
    "super",
    "on",
    "case",
    "match",
    "var",
    "signal",
    "static",
    "is",
    "local",
    "private",
    "override",
    "elseif",
    "then",
    "do",
    "tags",
    "pooled",
    "extends",
    "enum",
    "struct",
    "replicate",
    "maid",
    "reactive",
    "not",
    "nil",
    "return",
];

struct Writer<'a> {
    rng: &'a mut Rng,
    lines: Vec<String>,
    markers: Vec<(String, usize, usize)>,
    indent_unit: &'static str,
    depth: usize,
    /// Counter shared by the whole project so markers and locals are unique.
    counter: &'a mut usize,
    /// Field, method and marker names that must stay untouched in strings.
    shape: Shape,
    others: Vec<Shape>,
    enum_name: &'a str,
    /// Locals in scope, by kind. Truncated when a block closes.
    locals: Vec<(String, Kind)>,
    in_static: bool,
    in_init: bool,
}

impl Writer<'_> {
    fn fresh(&mut self, prefix: &str) -> String {
        *self.counter += 1;
        format!("{prefix}{}", self.counter)
    }

    fn line(&mut self, text: &str) {
        let mut line = self.indent_unit.repeat(self.depth);
        line.push_str(text);
        self.lines.push(line);
    }

    /// A line whose marker is tracked for the line and column properties.
    fn marked(&mut self, before: &str, after: &str) {
        let trap = *self.rng.pick(TRAPS);
        let member = self
            .shape
            .members
            .first()
            .map_or(String::new(), |member| format!(" {}", member.name));
        let marker = format!("\"{} {trap}{member}\"", self.fresh("m"));
        let indent = self.indent_unit.repeat(self.depth);
        let column = indent.chars().count() + before.chars().count() + 1;
        self.lines.push(format!("{indent}{before}{marker}{after}"));
        self.markers.push((marker, self.lines.len(), column));
    }

    fn noise(&mut self) {
        match self.rng.below(12) {
            0 => self.lines.push(String::new()),
            1 => {
                let trap = *self.rng.pick(TRAPS);
                self.line(&format!("-- {trap}"));
            }
            2 => {
                let trap = *self.rng.pick(TRAPS);
                self.line("--[[");
                self.line(&format!("  {trap}"));
                self.line("]]");
            }
            _ => {}
        }
    }

    fn trailing(&mut self) -> String {
        if self.rng.chance(15) {
            format!(" -- {}", self.rng.pick(TRAPS))
        } else {
            String::new()
        }
    }

    fn visible(&self, kind: Kind) -> Vec<String> {
        let mut names: Vec<String> = self
            .locals
            .iter()
            .filter(|(_, k)| *k == kind)
            .map(|(name, _)| name.clone())
            .collect();
        for member in &self.shape.members {
            if member.kind != kind
                || (self.in_static && !member.is_static)
                || (self.in_init && member.is_ready)
            {
                continue;
            }
            names.push(member.name.clone());
            // The explicit spellings must compile the same as the bare name.
            names.push(if member.is_static {
                format!("{}.{}", self.shape.name, member.name)
            } else {
                format!("self.{}", member.name)
            });
        }
        names
    }

    fn call(&mut self, method: &Method, depth: usize) -> String {
        let arguments: Vec<String> = method
            .params
            .iter()
            .map(|kind| self.expression(*kind, depth + 1))
            .collect();
        let arguments = arguments.join(", ");
        if method.is_static {
            if self.rng.chance(50) {
                format!("{}({arguments})", method.name)
            } else {
                format!("{}.{}({arguments})", self.shape.name, method.name)
            }
        } else if self.rng.chance(50) {
            format!("{}({arguments})", method.name)
        } else {
            format!("self:{}({arguments})", method.name)
        }
    }

    fn number(&mut self, depth: usize) -> String {
        let names = self.visible(Kind::Number);
        let roll = self.rng.below(if depth >= 3 { 4 } else { 12 });
        match roll {
            0 => (*self
                .rng
                .pick(&["0", "1", "42", "0x1F", "1e3", "1_000", "0.5", "3"]))
            .to_owned(),
            1..=3 if !names.is_empty() => self.rng.pick(&names).clone(),
            4 => {
                let op = *self.rng.pick(&["+", "-", "*", "/", "//", "%", "^"]);
                format!(
                    "({} {op} {})",
                    self.number(depth + 1),
                    self.number(depth + 1)
                )
            }
            5 => format!(
                "math.max({}, {})",
                self.number(depth + 1),
                self.number(depth + 1)
            ),
            6 => format!(
                "(if {} then {} else {})",
                self.flag(depth + 1),
                self.number(depth + 1),
                self.number(depth + 1)
            ),
            7 => {
                let lists = self.visible(Kind::List);
                if lists.is_empty() {
                    "7".to_owned()
                } else {
                    format!("#{}", self.rng.pick(&lists))
                }
            }
            8 => match &self.shape.constant {
                Some(constant) => constant.clone(),
                None => "9".to_owned(),
            },
            9 => {
                let candidates: Vec<Method> = self
                    .shape
                    .methods
                    .iter()
                    .filter(|method| {
                        method.returns == Some(Kind::Number)
                            && (method.is_static || !self.in_static)
                    })
                    .cloned()
                    .collect();
                if candidates.is_empty() {
                    "11".to_owned()
                } else {
                    let method = self.rng.pick(&candidates).clone();
                    self.call(&method, depth)
                }
            }
            10 => {
                // A static of another class, read through the class name.
                let candidates: Vec<String> = self
                    .others
                    .iter()
                    .flat_map(|other| {
                        other
                            .members
                            .iter()
                            .filter(|member| {
                                member.is_static
                                    && !member.is_private
                                    && member.kind == Kind::Number
                            })
                            .map(move |member| format!("{}.{}", other.name, member.name))
                    })
                    .collect();
                if candidates.is_empty() {
                    "13".to_owned()
                } else {
                    self.rng.pick(&candidates).clone()
                }
            }
            // Parenthesised: `--1` would start a comment.
            _ => format!("(-{})", self.number(depth + 1)),
        }
    }

    fn text(&mut self, depth: usize) -> String {
        let names = self.visible(Kind::Text);
        match self.rng.below(if depth >= 3 { 3 } else { 7 }) {
            0 | 1 => format!("\"{}\"", self.rng.pick(TRAPS)),
            2 if !names.is_empty() => self.rng.pick(&names).clone(),
            3 => format!("({} .. {})", self.text(depth + 1), self.text(depth + 1)),
            4 => format!("tostring({})", self.number(depth + 1)),
            5 => format!(
                "`n={{{}}} t={{{}}}`",
                self.number(depth + 1),
                self.text(depth + 1)
            ),
            _ => format!("'{}'", self.rng.pick(&["single", "it\\'s", "end", ""])),
        }
    }

    fn flag(&mut self, depth: usize) -> String {
        let names = self.visible(Kind::Flag);
        match self.rng.below(if depth >= 3 { 3 } else { 8 }) {
            0 => (*self.rng.pick(&["true", "false"])).to_owned(),
            1 | 2 if !names.is_empty() => self.rng.pick(&names).clone(),
            3 => {
                let op = *self.rng.pick(&["<", "<=", ">", ">=", "==", "~="]);
                format!("{} {op} {}", self.number(depth + 1), self.number(depth + 1))
            }
            4 => format!("(not {})", self.flag(depth + 1)),
            5 => {
                let op = *self.rng.pick(&["and", "or"]);
                format!("({} {op} {})", self.flag(depth + 1), self.flag(depth + 1))
            }
            6 => {
                let maybes = self.visible(Kind::Maybe);
                if maybes.is_empty() {
                    "true".to_owned()
                } else {
                    format!("{} ~= nil", self.rng.pick(&maybes))
                }
            }
            _ => {
                let modes = self.visible(Kind::Mode);
                if modes.is_empty() {
                    "false".to_owned()
                } else {
                    format!("{} == {}.Beta", self.rng.pick(&modes), self.enum_name)
                }
            }
        }
    }

    fn expression(&mut self, kind: Kind, depth: usize) -> String {
        match kind {
            Kind::Number => self.number(depth),
            Kind::Text => self.text(depth),
            Kind::Flag => self.flag(depth),
            Kind::List => {
                let names = self.visible(Kind::List);
                if names.is_empty() || self.rng.chance(30) {
                    format!(
                        "{{ {}, {} }}",
                        self.number(depth + 1),
                        self.number(depth + 1)
                    )
                } else {
                    self.rng.pick(&names).clone()
                }
            }
            Kind::Maybe => {
                if self.rng.chance(50) {
                    "nil".to_owned()
                } else {
                    self.number(depth + 1)
                }
            }
            Kind::Mode => format!(
                "{}.{}",
                self.enum_name,
                self.rng.pick(&["Alpha", "Beta", "Gamma"])
            ),
        }
    }

    /// A writable place of `kind`: a field (bare or explicit) or a local.
    fn place(&mut self, kind: Kind) -> Option<String> {
        let names = self.visible(kind);
        if names.is_empty() {
            None
        } else {
            Some(self.rng.pick(&names).clone())
        }
    }

    /// A block of `least` to `least + spread - 1` statements.
    fn block(&mut self, least: usize, spread: usize, nesting: usize) {
        let statements = least + self.rng.below(spread);
        let scope = self.locals.len();
        self.depth += 1;
        for _ in 0..statements {
            self.noise();
            self.statement(nesting);
        }
        self.depth -= 1;
        self.locals.truncate(scope);
    }

    fn statement(&mut self, nesting: usize) {
        // The simple forms come first and last; the block forms (9..=20) are
        // left out when the nesting is already deep.
        let roll = match self.rng.below(if nesting >= 3 { 15 } else { 27 }) {
            roll @ 0..=8 => roll,
            roll if nesting >= 3 => roll + 12,
            roll => roll,
        };
        let tail = self.trailing();
        match roll {
            0 | 1 => {
                let kind = *self.rng.pick(&[Kind::Number, Kind::Text]);
                let arguments = self.expression(kind, 0);
                self.marked("print(", &format!(", {arguments}){tail}"));
            }
            2 => {
                let kind = *self
                    .rng
                    .pick(&[Kind::Number, Kind::Text, Kind::Flag, Kind::List]);
                let value = self.expression(kind, 0);
                let name = self.fresh("v");
                let annotation = match (self.rng.chance(40), kind) {
                    (true, Kind::Number) => ": number",
                    (true, Kind::Text) => ": string",
                    (true, Kind::Flag) => ": boolean",
                    (true, Kind::List) => ": {number}",
                    _ => "",
                };
                self.line(&format!("local {name}{annotation} = {value}{tail}"));
                self.locals.push((name, kind));
            }
            3 | 4 => {
                if let Some(place) = self.place(Kind::Number) {
                    let op = *self
                        .rng
                        .pick(&["=", "+=", "-=", "*=", "/=", "//=", "%=", "^="]);
                    let value = self.number(0);
                    self.line(&format!("{place} {op} {value}{tail}"));
                } else {
                    self.marked("print(", &format!("){tail}"));
                }
            }
            5 => {
                if let Some(place) = self.place(Kind::Text) {
                    let op = *self.rng.pick(&["=", "..="]);
                    let value = self.text(0);
                    self.line(&format!("{place} {op} {value}{tail}"));
                } else {
                    self.marked("print(", &format!("){tail}"));
                }
            }
            6 => {
                if let Some(place) = self.place(Kind::Flag) {
                    let value = self.flag(0);
                    self.line(&format!("{place} = {value}{tail}"));
                } else {
                    self.marked("print(", &format!("){tail}"));
                }
            }
            7 => {
                if let Some(place) = self.place(Kind::List) {
                    let value = self.number(0);
                    self.line(&format!("table.insert({place}, {value}){tail}"));
                } else {
                    self.marked("print(", &format!("){tail}"));
                }
            }
            21 => {
                // Text before the marker that the compiler rewrites (a field
                // read) or that is not ASCII: the column must still map back.
                let first = self.text(0);
                let second = self.number(0);
                self.marked(&format!("print({first}, {second}, "), &format!("){tail}"));
            }
            22 => {
                // The marker inside a write to a field.
                match (self.place(Kind::Text), self.place(Kind::Number)) {
                    (Some(place), _) if self.rng.chance(50) => {
                        let op = *self.rng.pick(&["=", "..="]);
                        self.marked(&format!("{place} {op} "), &tail);
                    }
                    (_, Some(place)) => {
                        let op = *self.rng.pick(&["=", "+=", "-="]);
                        self.marked(&format!("{place} {op} #"), &tail);
                    }
                    _ => self.marked("print(", &format!("){tail}")),
                }
            }
            23 => {
                // Two statements on one line; the first is rewritten.
                match self.place(Kind::Number) {
                    Some(place) => {
                        let value = self.number(1);
                        self.marked(&format!("{place} += {value}; print("), &format!("){tail}"));
                    }
                    None => self.marked("print(", &format!("){tail}")),
                }
            }
            24 => {
                // One-line `if`, and a call without parentheses.
                let condition = self.flag(1);
                self.marked(
                    &format!("if {condition} then print "),
                    &format!(" end{tail}"),
                );
            }
            25 => {
                // A long string over several lines: its text is not code.
                let name = self.fresh("s");
                let trap = *self.rng.pick(TRAPS);
                self.line(&format!("local {name} = [["));
                self.lines.push(format!("  {trap}"));
                self.marked("", "");
                self.lines.push("end ]]".to_owned());
                self.line(&format!("print(#{name}){tail}"));
            }
            26 => {
                let name = self.fresh("helper");
                let parameter = self.fresh("p");
                self.line(&format!(
                    "local function {name}({parameter}: number): number{tail}"
                ));
                // A plain local function may not use members (MINT0310), so
                // its body uses only its parameter.
                self.depth += 1;
                self.marked("print(", ")");
                self.line(&format!("return ({parameter} :: number) + 1"));
                self.depth -= 1;
                self.line("end");
                self.line(&format!("print({name}(3) :: any)"));
            }
            8 => {
                // A call spread over several lines; the marker is not on the
                // first line of the statement.
                self.line("print(");
                self.depth += 1;
                let value = self.number(0);
                self.marked("", ",");
                self.line(&value);
                self.depth -= 1;
                self.line(&format!("){tail}"));
            }
            9 => {
                let condition = self.flag(0);
                self.line(&format!("if {condition} then{tail}"));
                self.block(1, 3, nesting + 1);
                if self.rng.chance(40) {
                    let condition = self.flag(0);
                    self.line(&format!("elseif {condition} then"));
                    self.block(1, 2, nesting + 1);
                }
                if self.rng.chance(50) {
                    self.line("else");
                    self.block(1, 2, nesting + 1);
                }
                self.line("end");
            }
            10 => {
                let index = self.fresh("i");
                let limit = self.number(1);
                let step = if self.rng.chance(30) { ", 2" } else { "" };
                self.line(&format!("for {index} = 1, {limit}{step} do{tail}"));
                let scope = self.locals.len();
                self.locals.push((index, Kind::Number));
                self.block(1, 3, nesting + 1);
                self.locals.truncate(scope);
                self.line("end");
            }
            11 => {
                let list = self.expression(Kind::List, 1);
                let item = self.fresh("item");
                let iterator = *self.rng.pick(&["ipairs", "pairs"]);
                self.line(&format!("for _, {item} in {iterator}({list}) do{tail}"));
                let scope = self.locals.len();
                self.locals.push((item, Kind::Number));
                self.block(1, 2, nesting + 1);
                if self.rng.chance(30) {
                    self.depth += 1;
                    let condition = self.flag(1);
                    self.line(&format!("if {condition} then continue end"));
                    self.depth -= 1;
                }
                self.locals.truncate(scope);
                self.line("end");
            }
            12 => {
                let condition = self.flag(0);
                self.line(&format!("while {condition} do{tail}"));
                self.block(1, 2, nesting + 1);
                self.depth += 1;
                self.line("break");
                self.depth -= 1;
                self.line("end");
            }
            13 => {
                self.line(&format!("repeat{tail}"));
                self.block(1, 2, nesting + 1);
                let condition = self.flag(0);
                self.line(&format!("until {condition}"));
            }
            14 => {
                // A table over several lines whose keys are spelled like the
                // class's own fields: keys are not field references.
                let name = self.fresh("t");
                let key = self
                    .shape
                    .members
                    .first()
                    .map_or("key".to_owned(), |member| member.name.clone());
                self.line(&format!("local {name} = {{{tail}"));
                self.depth += 1;
                let value = self.number(0);
                self.line(&format!("{key} = {value},"));
                self.marked("[", "] = true,");
                let value = self.text(0);
                self.line(&format!("other = {value},"));
                self.depth -= 1;
                self.line("}");
                // Reading the key back through the table is not a field read.
                self.line(&format!("print({name}.{key}, {name}.other)"));
            }
            15 => {
                let name = self.fresh("fn");
                let parameter = self.fresh("p");
                self.line(&format!(
                    "local {name} = function({parameter}: number): number{tail}"
                ));
                let scope = self.locals.len();
                self.locals.push((parameter, Kind::Number));
                self.block(1, 2, nesting + 1);
                self.depth += 1;
                let value = self.number(0);
                self.line(&format!("return {value}"));
                self.depth -= 1;
                self.locals.truncate(scope);
                self.line("end");
                self.line(&format!("print({name}(2))"));
            }
            16 => {
                if let Some(signal) = self.shape.signals.first().cloned()
                    && !self.in_static
                {
                    let value = self.number(0);
                    self.line(&format!("{signal}:Fire({value}){tail}"));
                } else {
                    self.marked("print(", &format!("){tail}"));
                }
            }
            17 => {
                let candidates: Vec<Method> = self
                    .shape
                    .methods
                    .iter()
                    .filter(|method| method.is_static || !self.in_static)
                    .cloned()
                    .collect();
                if candidates.is_empty() {
                    self.marked("print(", &format!("){tail}"));
                } else {
                    let method = self.rng.pick(&candidates).clone();
                    let call = self.call(&method, 0);
                    self.line(&format!("{call}{tail}"));
                }
            }
            18 => {
                // Another class: construct, call, read a field, destroy.
                let candidates: Vec<Shape> = self
                    .others
                    .iter()
                    .filter(|other| !other.takes_init_argument)
                    .cloned()
                    .collect();
                if candidates.is_empty() {
                    self.marked("print(", &format!("){tail}"));
                } else {
                    let other = self.rng.pick(&candidates).clone();
                    let name = self.fresh("obj");
                    self.line(&format!("local {name} = {}.new(){tail}", other.name));
                    if let Some(member) = other
                        .members
                        .iter()
                        .find(|member| !member.is_static && !member.is_private)
                    {
                        self.line(&format!("print({name}.{})", member.name));
                    }
                    if let Some(method) = other.methods.iter().find(|method| {
                        !method.is_static && !method.is_private && method.params.is_empty()
                    }) {
                        self.line(&format!("{name}:{}()", method.name));
                    }
                    self.line(&format!("print({name} is {})", other.name));
                    self.line(&format!("{name}:Destroy()"));
                }
            }
            19 => {
                let modes = self.visible(Kind::Mode);
                if modes.is_empty() {
                    self.marked("print(", &format!("){tail}"));
                } else {
                    let subject = self.rng.pick(&modes).clone();
                    self.line(&format!("match {subject}{tail}"));
                    for case in ["Alpha", "Beta"] {
                        self.line(&format!("case {}.{case}", self.enum_name));
                        self.block(1, 2, nesting + 1);
                    }
                    if self.rng.chance(50) {
                        self.line(&format!("case {}.Gamma", self.enum_name));
                    } else {
                        self.line("else");
                    }
                    self.block(1, 0, nesting + 1);
                    self.line("end");
                }
            }
            _ => {
                self.line(&format!("do{tail}"));
                self.block(1, 2, nesting + 1);
                self.line("end");
            }
        }
    }
}

fn kind_type(kind: Kind, enum_name: &str) -> String {
    match kind {
        Kind::Number => "number".to_owned(),
        Kind::Text => "string".to_owned(),
        Kind::Flag => "boolean".to_owned(),
        Kind::List => "{number}".to_owned(),
        Kind::Maybe => "number?".to_owned(),
        Kind::Mode => enum_name.to_owned(),
    }
}

fn kind_default(kind: Kind, enum_name: &str, rng: &mut Rng) -> String {
    match kind {
        Kind::Number => (*rng.pick(&["0", "100", "-3", "0.25"])).to_owned(),
        Kind::Text => format!("\"{}\"", rng.pick(TRAPS)),
        Kind::Flag => (*rng.pick(&["true", "false"])).to_owned(),
        Kind::List => (*rng.pick(&["{}", "{ 1, 2, 3 }"])).to_owned(),
        Kind::Maybe => "nil".to_owned(),
        Kind::Mode => format!("{enum_name}.Alpha"),
    }
}

/// Write one class. `index` makes its member names unique in the project, so
/// a local of one class can never shadow a member of another through
/// inheritance.
fn class(
    rng: &mut Rng,
    counter: &mut usize,
    index: usize,
    earlier: &[Shape],
    enum_name: &str,
) -> (Source, Shape) {
    let letter = (b'A' + index as u8) as char;
    let name = format!("Gen{letter}");
    // Mint allows one level of user-class inheritance, so only a class
    // without a parent can be extended.
    let roots: Vec<Shape> = earlier
        .iter()
        .filter(|shape| !shape.has_parent)
        .cloned()
        .collect();
    let parent = if !roots.is_empty() && rng.chance(45) {
        Some(rng.pick(&roots).clone())
    } else {
        None
    };
    let mut shape = Shape {
        name: name.clone(),
        has_parent: parent.is_some(),
        ..Shape::default()
    };
    if let Some(parent) = &parent {
        // Inherited members are visible by their bare names. Statics are not
        // inherited by bare name, and a module constant is file-local.
        shape.members = parent
            .members
            .iter()
            .filter(|member| !member.is_static && !member.is_private)
            .cloned()
            .collect();
        shape.methods = parent
            .methods
            .iter()
            .filter(|method| !method.is_static && !method.is_private)
            .cloned()
            .collect();
        shape.signals = parent.signals.clone();
        shape.takes_init_argument = parent.takes_init_argument;
    }

    let indent_unit = if rng.chance(25) { "\t" } else { "    " };
    let mut writer = Writer {
        rng,
        lines: Vec::new(),
        markers: Vec::new(),
        indent_unit,
        depth: 0,
        counter,
        shape: shape.clone(),
        others: earlier.to_vec(),
        enum_name,
        locals: Vec::new(),
        in_static: false,
        in_init: false,
    };

    // Header.
    if writer.rng.chance(50) {
        writer.line("--!strict");
    }
    for _ in 0..writer.rng.below(3) {
        writer.noise();
    }
    let extends = parent
        .as_ref()
        .map(|parent| format!("extends {}", parent.name));
    let class_name = format!("className {name}");
    // Both header orders are valid.
    if writer.rng.chance(50) {
        if let Some(extends) = &extends {
            writer.line(extends);
        }
        writer.line(&class_name);
    } else {
        writer.line(&class_name);
        if let Some(extends) = &extends {
            writer.line(extends);
        }
    }
    if writer.rng.chance(20) {
        let capacity = 1 + writer.rng.below(8);
        writer.line(&format!("pooled {capacity}"));
    }
    if writer.rng.chance(20) {
        writer.line(&format!("tags Tag{letter}, Shared"));
    }
    writer.noise();
    if writer.rng.chance(60) {
        let constant = format!("LIMIT_{letter}");
        writer.line(&format!("local {constant} = {}", 10 + index));
        writer.shape.constant = Some(constant);
    }

    // Fields.
    let kinds = [
        Kind::Number,
        Kind::Number,
        Kind::Text,
        Kind::Flag,
        Kind::List,
        Kind::Maybe,
        Kind::Mode,
    ];
    for field in 0..1 + writer.rng.below(6) {
        writer.noise();
        let kind = *writer.rng.pick(&kinds);
        let member = format!("{}{letter}{field}", writer.rng.pick(STEMS));
        let is_static = writer.rng.chance(20) && kind != Kind::Mode;
        let default = kind_default(kind, enum_name, writer.rng);
        let tail = writer.trailing();
        let scalar = matches!(kind, Kind::Number | Kind::Text | Kind::Flag);
        let prefix = if is_static {
            "static "
        } else if writer.rng.chance(15) {
            "private "
        } else if scalar && writer.rng.chance(20) {
            // Every write to a reactive field is rewritten to fire a signal.
            "reactive "
        } else if writer.rng.chance(10) {
            "@ready "
        } else {
            ""
        };
        if kind == Kind::Number && writer.rng.chance(25) {
            // The inferred form.
            writer.line(&format!("{prefix}var {member} := 5{tail}"));
        } else {
            writer.line(&format!(
                "{prefix}var {member}: {} = {default}{tail}",
                kind_type(kind, enum_name)
            ));
        }
        writer.shape.members.push(Member {
            name: member,
            kind,
            is_static,
            is_private: prefix == "private ",
            is_ready: prefix == "@ready ",
        });
    }
    if writer.shape.signals.is_empty() && writer.rng.chance(50) {
        let signal = format!("Sig{letter}");
        writer.line(&format!("signal {signal}(amount: number)"));
        writer.shape.signals.push(signal);
    }

    // Methods. A method may call any method declared before it, so there is
    // no recursion to reason about.
    let mut declared: Vec<Method> = Vec::new();
    let inherited = writer.shape.methods.clone();
    writer.shape.methods.clear();
    if parent.is_none() && writer.rng.chance(40) {
        writer.noise();
        let argument = writer.rng.chance(40);
        if argument {
            let parameter = writer.fresh("p");
            writer.line(&format!("func _init({parameter}: number = 3)"));
            writer.locals.push((parameter, Kind::Number));
            writer.shape.takes_init_argument = true;
        } else {
            writer.line("func _init()");
        }
        writer.in_init = true;
        writer.block(1, 3, 1);
        writer.in_init = false;
        writer.locals.clear();
        writer.line("end");
    }
    for method in 0..1 + writer.rng.below(4) {
        writer.noise();
        let method_name = format!("{}M{letter}{method}", writer.rng.pick(STEMS));
        let is_static = writer.rng.chance(25);
        let returns = if writer.rng.chance(50) {
            Some(Kind::Number)
        } else {
            None
        };
        let mut params = Vec::new();
        let mut signature = Vec::new();
        for _ in 0..writer.rng.below(3) {
            let kind = *writer.rng.pick(&[Kind::Number, Kind::Text, Kind::Flag]);
            let parameter = writer.fresh("p");
            signature.push(format!("{parameter}: {}", kind_type(kind, enum_name)));
            writer.locals.push((parameter, kind));
            params.push(kind);
        }
        let prefix = if is_static {
            "static "
        } else if writer.rng.chance(15) {
            "private "
        } else {
            ""
        };
        let result = if returns.is_some() { ": number" } else { "" };
        writer.line(&format!(
            "{prefix}func {method_name}({}){result}",
            signature.join(", ")
        ));
        writer.in_static = is_static;
        writer.block(1, 5, 1);
        if returns.is_some() {
            writer.depth += 1;
            let value = writer.number(0);
            writer.line(&format!("return {value}"));
            writer.depth -= 1;
        }
        writer.in_static = false;
        writer.locals.clear();
        writer.line("end");
        let method = Method {
            name: method_name,
            params,
            returns,
            is_static,
            is_private: prefix == "private ",
        };
        writer.shape.methods.push(method.clone());
        declared.push(method);
    }
    // An override that calls the parent's version.
    if let Some(target) = inherited
        .iter()
        .find(|method| method.params.is_empty() && method.returns == Some(Kind::Number))
        .cloned()
        && writer.rng.chance(60)
    {
        writer.noise();
        writer.line(&format!("override func {}(): number", target.name));
        writer.block(1, 0, 1);
        writer.depth += 1;
        let value = writer.number(0);
        writer.line(&format!("return super.{}() + {value}", target.name));
        writer.depth -= 1;
        writer.line("end");
    }
    // A handler for the class's own signal.
    if let Some(signal) = writer.shape.signals.first().cloned()
        && !writer.shape.has_parent
        && writer.rng.chance(60)
    {
        writer.noise();
        let parameter = writer.fresh("p");
        writer.line(&format!("on {signal}({parameter}: number)"));
        writer.locals.push((parameter, Kind::Number));
        writer.block(1, 2, 1);
        writer.locals.clear();
        writer.line("end");
    }
    for _ in 0..writer.rng.below(2) {
        writer.noise();
    }

    let mut shape = writer.shape.clone();
    shape.methods.extend(inherited);
    let lines = writer.lines.len();
    let ending = if writer.rng.chance(25) { "\r\n" } else { "\n" };
    let mut text = writer.lines.join(ending);
    if writer.rng.chance(80) {
        text.push_str(ending);
    }
    let source = Source {
        name,
        text,
        markers: writer.markers,
        lines,
    };
    let _ = declared;
    (source, shape)
}

fn generate(rng: &mut Rng) -> Vec<Source> {
    let mut counter = 0;
    let enum_name = "GenMode";
    let mut sources = vec![Source {
        name: enum_name.to_owned(),
        text: format!("enum {enum_name}\n    Alpha\n    Beta\n    Gamma\nend\n"),
        markers: Vec::new(),
        lines: 5,
    }];
    let mut shapes = Vec::new();
    for index in 0..1 + rng.below(4) {
        let (source, shape) = class(rng, &mut counter, index, &shapes, enum_name);
        sources.push(source);
        shapes.push(shape);
    }
    sources
}

// ---------------------------------------------------------------------------
// Properties
// ---------------------------------------------------------------------------

fn write_project(root: &Path, sources: &[Source]) {
    let _ = fs::remove_dir_all(root);
    fs::create_dir_all(root.join("src")).expect("create the scratch project");
    fs::write(root.join("mint.config"), CONFIG).expect("write mint.config");
    fs::write(root.join("default.project.json"), PROJECT).expect("write the Rojo project");
    for source in sources {
        fs::write(
            root.join("src").join(format!("{}.mint", source.name)),
            &source.text,
        )
        .expect("write a source");
    }
}

fn all_files(dir: &Path, base: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            all_files(&path, base, out);
        } else if let (Ok(relative), Ok(bytes)) = (path.strip_prefix(base), fs::read(&path)) {
            out.insert(relative.to_path_buf(), bytes);
        }
    }
}

/// Check every property on one generated project. `Err` describes the first
/// property that does not hold.
fn check(root: &Path, sources: &[Source]) -> Result<(), String> {
    write_project(root, sources);
    let first = build_report(root, BuildTarget::Roblox).map_err(|diagnostics| {
        let mut text = "1. a generated project did not build:\n".to_owned();
        for diagnostic in &diagnostics.0 {
            let _ = writeln!(text, "{diagnostic}");
        }
        text
    })?;
    let mut before = BTreeMap::new();
    all_files(&root.join("out"), root, &mut before);

    // 2. Every generated Luau file re-parses.
    for (path, bytes) in &before {
        if path.extension().is_some_and(|e| e == "luau") {
            let text = String::from_utf8(bytes.clone())
                .map_err(|_| format!("2. {} is not UTF-8", path.display()))?;
            if let Err(errors) = full_moon::parse(&text) {
                return Err(format!(
                    "2. {} does not re-parse: {errors:?}",
                    path.display()
                ));
            }
        }
    }

    for source in sources.iter().filter(|source| !source.markers.is_empty()) {
        let out_path = root
            .join("out/shared")
            .join(format!("{}.luau", source.name));
        let output = fs::read_to_string(&out_path)
            .map_err(|error| format!("3. {}: {error}", out_path.display()))?;
        let output_lines: Vec<&str> = output.lines().collect();
        // 3. Lines are kept.
        if output_lines.len() < source.lines {
            return Err(format!(
                "3. {} has {} lines, its source has {}",
                source.name,
                output_lines.len(),
                source.lines
            ));
        }
        let map_path = root
            .join(".mint/maps/shared")
            .join(format!("{}.mintmap", source.name));
        let map: mint_core::sourcemap::SourceMap = serde_json::from_slice(
            &fs::read(&map_path).map_err(|error| format!("4. {}: {error}", map_path.display()))?,
        )
        .map_err(|error| format!("4. {}: {error}", map_path.display()))?;
        for (marker, line, column) in &source.markers {
            let text = output_lines.get(line - 1).copied().unwrap_or("");
            let Some(byte) = text.find(marker.as_str()) else {
                return Err(format!(
                    "3. {}: marker {marker} is on source line {line} but output line {line} is `{text}`",
                    source.name
                ));
            };
            if output.matches(marker.as_str()).count() != 1 {
                return Err(format!(
                    "3. {}: marker {marker} appears {} times in the output",
                    source.name,
                    output.matches(marker.as_str()).count()
                ));
            }
            // 4. The source map sends the marker back to where it came from.
            let output_column = text[..byte].chars().count() + 1;
            let found = map.lookup(*line, output_column);
            if found != Some((*line, *column)) {
                return Err(format!(
                    "4. {}: marker {marker} at output {line}:{output_column} maps to {found:?}, its source position is {line}:{column}\n   output line: `{text}`",
                    source.name
                ));
            }
        }
        for generated in 1..=output_lines.len() {
            match map.lookup(generated, 1) {
                Some((line, column))
                    if (1..=source.lines.max(1)).contains(&line) && column >= 1 => {}
                other => {
                    return Err(format!(
                        "4. {}: output line {generated} maps to {other:?}; the source has {} lines",
                        source.name, source.lines
                    ));
                }
            }
        }
    }

    // 5. Idempotence.
    let second = build_report(root, BuildTarget::Roblox)
        .map_err(|diagnostics| format!("5. the second build failed: {diagnostics:?}"))?;
    if second.written != 0 {
        return Err(format!(
            "5. the second build wrote {} files",
            second.written
        ));
    }
    let mut after = BTreeMap::new();
    all_files(&root.join("out"), root, &mut after);
    if before != after {
        return Err("5. out/ changed on the second build".to_owned());
    }
    if first.files.len() != second.files.len() {
        return Err("5. the second build reports a different file list".to_owned());
    }

    // 6. Determinism: the same sources elsewhere give the same bytes.
    let twin = root.with_extension("twin");
    write_project(&twin, sources);
    let result = build_report(&twin, BuildTarget::Roblox);
    let mut elsewhere = BTreeMap::new();
    all_files(&twin.join("out"), &twin, &mut elsewhere);
    let _ = fs::remove_dir_all(&twin);
    result.map_err(|diagnostics| format!("6. the twin build failed: {diagnostics:?}"))?;
    if before != elsewhere {
        let differing: Vec<String> = before
            .iter()
            .filter(|(path, bytes)| elsewhere.get(*path) != Some(*bytes))
            .map(|(path, _)| path.display().to_string())
            .collect();
        return Err(format!(
            "6. the same sources built in another directory differ in: {}",
            differing.join(", ")
        ));
    }
    Ok(())
}

fn scratch_root(label: &str) -> PathBuf {
    mint_core::paths::canonical(&std::env::temp_dir())
        .unwrap()
        .join(format!(
            "mint-prop-{label}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
}

#[test]
fn generated_projects_build_reparse_keep_lines_map_back_and_rebuild_identically() {
    let seed = env_number("MINT_PROP_SEED", 0x4D49_4E54_0007);
    let cases = env_number("MINT_PROP_CASES", 24) as usize;
    let mut failures = Vec::new();
    let mut statements = 0;
    for case in 0..cases {
        // One generator per case, so a case replays without the ones before.
        let mut rng = Rng(seed
            .wrapping_add(case as u64)
            .wrapping_mul(0x9E37_79B9_7F4A_7C15)
            | 1);
        let sources = generate(&mut rng);
        statements += sources
            .iter()
            .map(|source| source.markers.len())
            .sum::<usize>();
        let root = scratch_root("case");
        match check(&root, &sources) {
            // `MINT_PROP_KEEP=1` leaves every project on disk for reading.
            Ok(()) if std::env::var_os("MINT_PROP_KEEP").is_some() => {
                eprintln!("case {case}: {}", root.display());
            }
            Ok(()) => {
                let _ = fs::remove_dir_all(&root);
            }
            Err(reason) => {
                failures.push(format!(
                    "case {case} (seed {seed}), project kept at {}:\n{reason}",
                    root.display()
                ));
                if failures.len() >= 5 {
                    break;
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} generated project(s) broke a property:\n\n{}",
        failures.len(),
        failures.join("\n\n")
    );
    // The generator must actually exercise the properties.
    assert!(
        cases == 0 || statements >= cases,
        "the generator produced only {statements} tracked statements in {cases} projects"
    );
}

/// Negative control: the checker is not vacuous. A marker recorded on the
/// wrong line, and one recorded at the wrong column, must both be reported.
#[test]
fn the_checker_rejects_a_wrong_line_and_a_wrong_column() {
    let source = |line: usize, column: usize| {
        vec![Source {
            name: "Control".to_owned(),
            text: "className Control\nvar hp: number = 1\nfunc Show()\n    print(\"caf\u{e9}\", hp, \"m1 end\")\nend\n"
                .to_owned(),
            markers: vec![("\"m1 end\"".to_owned(), line, column)],
            lines: 5,
        }]
    };
    let root = scratch_root("control");
    // The true position: line 4, character column 23. `hp` becomes `self.hp`
    // before it, so the output column differs and only the map can recover
    // 23; the `\u{e9}` before it is one character but two bytes.
    assert_eq!(check(&root, &source(4, 23)), Ok(()));
    let wrong_line = check(&root, &source(3, 23)).expect_err("a wrong line must fail");
    assert!(wrong_line.starts_with("3. "), "{wrong_line}");
    let wrong_column = check(&root, &source(4, 24)).expect_err("a wrong column must fail");
    assert!(wrong_column.starts_with("4. "), "{wrong_column}");
    let _ = fs::remove_dir_all(&root);
}
