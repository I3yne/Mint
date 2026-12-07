//! Round 8 M3 (D153): the marked copies compile, and the cursor is found in
//! what the compiler makes of them.
//!
//! For each line typed into a function body, with `|` where the cursor is:
//! `probe` gives the copies, they are compiled in order as the language
//! server does, and `place` gives the generated module without the marker.
//! The table says what the cursor's line is there, up to the cursor. That
//! line is what luau-lsp is asked about, so it has to be the line the
//! author means: `position.` in a class is `self.position.`.
use mint_core::build::{BuildTarget, Session};
use mint_core::complete::Request;
use mint_core::complete::probe::{self, MARKER, Place, Probe};
use mint_core::config::Side;
use mint_core::plugins::PluginSet;
use std::path::PathBuf;

const HERO: &str = "className Hero\n\nvar position: Vector3 = Vector3.zero\nvar hp: number = 100\nsignal Died(reason: string)\n\nfunc Damage(amount: number)\n    local left = hp - amount\n    hp = left\nend\n\nfunc Heal(amount: number): number\n    hp += amount\n    return hp\nend\n\nstatic func Make(): number\n    return 1\nend\n";
const ENEMY: &str =
    "className Enemy\n\nvar speed: number = 1\n\nstatic func Count(): number\n    return 0\nend\n";
const CLOCK: &str = "extends System\nclassName Clock\n\nvar ticks: number = 0\n\nfunc Now(): number\n    return ticks\nend\n";
const CONFIG: &str = "src = src\nout = out\nproject = default.project.json\ncache = .mint\ndefaultSide = shared\nbootstrap = false\n";
const PROJECT: &str = r#"{"name":"P","tree":{"$className":"DataModel","ReplicatedStorage":{"Shared":{"$path":"out/shared"}},"ServerScriptService":{"Server":{"$path":"out/server"}},"StarterPlayer":{"StarterPlayerScripts":{"Client":{"$path":"out/client"}}}}}"#;

struct Stage {
    /// The text of `Hero.mint` the lines are typed into.
    source: String,
    root: PathBuf,
    session: Session,
    plugins: PluginSet,
}

impl Drop for Stage {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn stage(label: &str) -> Stage {
    let root = mint_core::paths::canonical(&std::env::temp_dir())
        .unwrap()
        .join(format!("mint-probe-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("mint.config"), CONFIG).unwrap();
    std::fs::write(root.join("default.project.json"), PROJECT).unwrap();
    for (name, text) in [
        ("Hero.mint", HERO),
        ("Enemy.mint", ENEMY),
        ("Clock.mint", CLOCK),
    ] {
        std::fs::write(root.join("src").join(name), text).unwrap();
    }
    let plugins = PluginSet::load(&root, &[]).unwrap();
    let session = Session::new(&root, BuildTarget::Roblox, None);
    Stage {
        source: HERO.to_owned(),
        root,
        session,
        plugins,
    }
}

/// What a request gives: no probe at all, a probe of which no copy
/// compiles, or the place.
#[derive(Debug)]
enum Outcome {
    NotProbed,
    NoneCompiles(Vec<String>),
    Found {
        probe: Probe,
        place: Place,
        /// Which copy compiled, counted from 0.
        copy: usize,
    },
}

impl Stage {
    /// `typed` (with `|` at the cursor) after the line `after` of `Hero.mint`.
    fn ask(&mut self, after: &str, typed: &str) -> Outcome {
        self.ask_for(after, typed, false)
    }

    /// The same for signature help: the cursor is among the arguments of a
    /// call.
    fn ask_in_call(&mut self, after: &str, typed: &str) -> Outcome {
        self.ask_for(after, typed, true)
    }

    fn ask_for(&mut self, after: &str, typed: &str, in_call: bool) -> Outcome {
        let cursor = typed.find('|').expect("a `|` marks the cursor");
        let line = format!("{}{}", &typed[..cursor], &typed[cursor + 1..]);
        let text = self
            .source
            .replacen(&format!("{after}\n"), &format!("{after}\n{line}\n"), 1);
        assert_ne!(text, self.source, "`{after}` is a line of the file");
        let before = text.find(&format!("{after}\n{line}\n")).unwrap() + after.len() + 1 + cursor;
        let number = text[..before].matches('\n').count() + 1;
        let column = text[..before]
            .rsplit('\n')
            .next()
            .unwrap_or("")
            .chars()
            .count()
            + 1;
        let request = Request {
            text: &text,
            stem: "Hero",
            line: number,
            column,
            default_side: Some(Side::Shared),
            files: &[],
            plugins: &self.plugins,
            packages: &[],
        };
        let found = if in_call {
            probe::probe_in_call(&request)
        } else {
            probe::probe(&request)
        };
        let Some(probe) = found else {
            return Outcome::NotProbed;
        };
        let path = self.root.join("src/Hero.mint");
        let mut errors = vec![];
        for (index, copy) in probe.copies.iter().enumerate() {
            assert_eq!(copy.text.matches(MARKER).count(), 1, "{}", copy.text);
            self.session.set_overlay(&path, &copy.text);
            let Ok(check) = self.session.check(None) else {
                panic!("the check was cancelled");
            };
            self.session.clear_overlay(&path);
            if check.failed {
                errors.push(
                    check
                        .diagnostics
                        .iter()
                        .map(|diagnostic| format!("{} {}", diagnostic.code, diagnostic.message))
                        .collect::<Vec<_>>()
                        .join("; "),
                );
                continue;
            }
            let output = &check
                .sources
                .iter()
                .find(|source| source.path == path)
                .expect("Hero.mint is a source")
                .output;
            let generated = std::str::from_utf8(check.output(output).unwrap()).unwrap();
            let Some(place) = probe::place(generated, &probe, copy) else {
                errors.push(format!("copy {index} compiles; the marker is not placed"));
                continue;
            };
            assert!(!place.text.contains(MARKER), "{}", place.text);
            // Only the cursor's line differs from what was compiled.
            assert_eq!(
                place.text.matches('\n').count(),
                generated.matches('\n').count()
            );
            return Outcome::Found {
                probe,
                place,
                copy: index,
            };
        }
        Outcome::NoneCompiles(errors)
    }
}

/// The cursor's line in the generated module up to the cursor, `|`, and the
/// rest of that line.
fn shown(place: &Place) -> String {
    let line = place.text.split('\n').nth(place.line - 1).unwrap_or("");
    let chars: Vec<char> = line.chars().collect();
    let at = (place.column - 1).min(chars.len());
    format!(
        "{}|{}",
        chars[..at].iter().collect::<String>(),
        chars[at..].iter().collect::<String>()
    )
}

const IN_DAMAGE: &str = "    local left = hp - amount";

#[test]
fn the_cursor_is_found_on_the_line_the_compiler_made() {
    let mut stage = stage("found");
    let mut failures = vec![];
    for (typed, expected) in [
        // A member of a field: only the compiler knows it is `self.`.
        ("    position.|", "    self.position.|"),
        ("    position:|", "    self.position:|"),
        ("    position.Mag|", "    self.position.Mag|"),
        // The cursor inside a word: the whole word is put back.
        ("    position.Mag|nitude", "    self.position.Mag|nitude"),
        ("    position.|Magnitude", "    self.position.|Magnitude"),
        (
            "    local size = position.|",
            "    local size = self.position.|",
        ),
        ("    hp = position.|", "    self.hp = self.position.|"),
        (
            "    hp += position.X + position.|",
            "    self.hp += self.position.X + self.position.|",
        ),
        // `return` ends a block: it gets one of its own.
        ("    return position.|", "    do return self.position.| end"),
        ("    return le|", "    do return le| end"),
        // A local, a parameter, a class of the project, `self`, a global.
        ("    left.|", "    left.|"),
        ("    amount.|", "    amount.|"),
        ("    Enemy.|", "    Enemy.|"),
        ("    Enemy.new():|", "    Enemy.new():|"),
        ("    Enemy.new().sp|", "    Enemy.new().sp|"),
        ("    Clock.|", "    Clock.|"),
        ("    self.|", "    self.|"),
        ("    self:|", "    self:|"),
        ("    task.|", "    task.|"),
        ("    Vector3.new(1, 2, 3).|", "    Vector3.new(1, 2, 3).|"),
        // A signal of the class.
        ("    Died:|", "    self.Died:|"),
        // A free name.
        ("    le|", "    le|"),
        ("    |", "    |"),
        ("    local size = |", "    local size = |"),
        ("    local size = le|", "    local size = le|"),
        (
            "    local size = hp + le|",
            "    local size = self.hp + le|",
        ),
        ("    hp = |", "    self.hp = |"),
        (
            "    local words = \"a\" .. le|",
            "    local words = \"a\" .. le|",
        ),
        // Brackets that are open are closed.
        ("    print(|", "    print(|)"),
        ("    print(position.|", "    print(self.position.|)"),
        ("    print(position.X, |", "    print(self.position.X, |)"),
        ("    print(position.|)", "    print(self.position.|)"),
        (
            "    local list = {hp, le|",
            "    local list = {self.hp, le|}",
        ),
        (
            "    local list = {first = position.|",
            "    local list = {first = self.position.|}",
        ),
        ("    print(left[|", "    print(left[|])"),
        // A call of a method of the class.
        ("    Heal(|", "    self:Heal(|)"),
        ("    Heal(position.|", "    self:Heal(self.position.|)"),
        (
            "    local healed = Heal(le|",
            "    local healed = self:Heal(le|)",
        ),
        // A block that has no body yet gets one.
        ("    if position.|", "    if self.position.| then end"),
        (
            "    if hp > 1 and le|",
            "    if self.hp > 1 and le| then end",
        ),
        ("    if position.| then", "    if self.position.| then end"),
        ("    while position.|", "    while self.position.| do end"),
        ("    for _, item in le|", "    for _, item in le| do end"),
        (
            "    for index = 1, position.|",
            "    for index = 1, self.position.| do end",
        ),
        // A comment after the cursor stays a comment.
        (
            "    print(position.| -- later",
            "    print(self.position.|) -- later",
        ),
    ] {
        match stage.ask(IN_DAMAGE, typed) {
            Outcome::Found { place, .. } => {
                let found = shown(&place);
                if found != expected {
                    failures.push(format!("`{typed}`: `{found}`, expected `{expected}`"));
                }
            }
            other => failures.push(format!("`{typed}`: {other:?}")),
        }
    }
    assert!(
        failures.is_empty(),
        "FAIL: {} line(s):\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn a_block_inside_a_block_and_a_static_function_are_bodies_too() {
    let mut stage = stage("nested");
    // In `Heal`, after `hp += amount`.
    match stage.ask(
        "    hp += amount",
        "    if amount > 1 then\n        position.|\n    end",
    ) {
        Outcome::Found { place, .. } => assert_eq!(shown(&place), "        self.position.|"),
        other => panic!("{other:?}"),
    }
    // A static function has no `self`: a field does not compile there, and
    // nothing is asked.
    match stage.ask("static func Make(): number", "    position.|") {
        Outcome::NoneCompiles(errors) => {
            assert!(errors[0].contains("MINT0313"), "{errors:?}");
        }
        other => panic!("{other:?}"),
    }
    match stage.ask("static func Make(): number", "    Enemy.|") {
        Outcome::Found { place, .. } => assert_eq!(shown(&place), "    Enemy.|"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_first_copy_calls_the_marker_and_the_second_does_not() {
    let mut stage = stage("copies");
    // A call is a statement; a bare name is not. So at the start of a
    // statement only the copy with `()` compiles.
    let Outcome::Found { probe, copy, .. } = stage.ask(IN_DAMAGE, "    position.|") else {
        panic!("not found");
    };
    assert_eq!(copy, 0);
    assert!(probe.copies[0].call);
    assert!(
        probe.copies[0]
            .text
            .contains("    position.__mint_cursor__()\n")
    );
    assert_eq!(probe.copies.len(), 2);
    assert!(
        probe.copies[1]
            .text
            .contains("    position.__mint_cursor__\n")
    );
    assert_eq!(
        (probe.word.as_str(), probe.start, probe.typed, probe.member),
        ("", 14, 0, true)
    );
    // A free name hangs on a global, so that it is not an unknown name.
    let Outcome::Found { probe, .. } = stage.ask(IN_DAMAGE, "    le|") else {
        panic!("not found");
    };
    assert!(
        probe.copies[0]
            .text
            .contains("    math.__mint_cursor__()\n")
    );
    assert_eq!(
        (probe.word.as_str(), probe.start, probe.typed, probe.member),
        ("le", 5, 2, false)
    );
    // Where the author already wrote the call, none is added.
    let Outcome::Found { probe, place, .. } = stage.ask(IN_DAMAGE, "    Enemy.Cou|(1)") else {
        panic!("not found");
    };
    assert!(probe.copies.iter().all(|copy| !copy.call));
    assert_eq!(shown(&place), "    Enemy.Cou|(1)");
}

#[test]
fn a_block_that_is_complete_is_left_as_it_is() {
    let stage = stage("complete");
    // The condition of an `if` that has its `end`, a `return` that is the
    // last statement: the first copy compiles, nothing is added.
    let text = HERO.replace(
        "    hp = left\n",
        "    if position. then\n        hp = left\n    end\n",
    );
    let probe = probe::probe(&Request {
        text: &text,
        stem: "Hero",
        line: 9,
        column: 17,
        default_side: Some(Side::Shared),
        files: &[],
        plugins: &stage.plugins,
        packages: &[],
    })
    .expect("probed");
    assert!(
        probe.copies[0]
            .text
            .contains("    if position.__mint_cursor__() then\n        hp = left\n")
    );
    let text = HERO.replace("    return hp\n", "    return position.\n");
    let probe = probe::probe(&Request {
        text: &text,
        stem: "Hero",
        line: 14,
        column: 21,
        default_side: Some(Side::Shared),
        files: &[],
        plugins: &stage.plugins,
        packages: &[],
    })
    .expect("probed");
    assert!(
        probe.copies[0]
            .text
            .contains("    return position.__mint_cursor__\nend"),
        "{}",
        probe.copies[0].text
    );
}

#[test]
fn a_member_named_like_the_holder_of_the_marker_is_no_obstacle() {
    // `math.__mint_cursor__()` is `self.math.__mint_cursor__()` in a class
    // with a field `math`. Another global holds the marker then.
    let mut stage = stage("holder");
    stage.source = HERO.replace(
        "var hp: number = 100\n",
        "var hp: number = 100\nvar math: number = 1\n",
    );
    match stage.ask(IN_DAMAGE, "    le|") {
        Outcome::Found { probe, place, .. } => {
            assert_eq!(probe.holder, Some("table"));
            assert!(
                probe.copies[0]
                    .text
                    .contains("    table.__mint_cursor__()\n")
            );
            assert_eq!(shown(&place), "    le|");
        }
        other => panic!("{other:?}"),
    }
    match stage.ask(IN_DAMAGE, "    math.|") {
        Outcome::Found { place, .. } => assert_eq!(shown(&place), "    self.math.|"),
        other => panic!("{other:?}"),
    }
    // A generated module in which the holder is not a global after all (a
    // parent's member, which the buffer does not show): no place.
    let Outcome::Found { probe, .. } = stage.ask(IN_DAMAGE, "    le|") else {
        panic!("not found");
    };
    let generated = "function Hero.Damage(self)\n    self.table.__mint_cursor__()\nend\n";
    assert_eq!(probe::place(generated, &probe, &probe.copies[0]), None);
    let generated = "function Hero.Damage(self)\n    table.__mint_cursor__()\nend\n";
    let place = probe::place(generated, &probe, &probe.copies[0]).expect("placed");
    assert_eq!(place.text, "function Hero.Damage(self)\n    le\nend\n");
    assert_eq!((place.line, place.column), (2, 7));
    // The marker twice: the compiler copied the line (a `match`, say).
    let generated = "    table.__mint_cursor__()\n    table.__mint_cursor__()\n";
    assert_eq!(probe::place(generated, &probe, &probe.copies[0]), None);
}

#[test]
fn where_no_name_is_used_nothing_is_probed() {
    let mut stage = stage("none");
    for typed in [
        // A comment, a string.
        "    -- position.|",
        "    print(1) -- position.|",
        "    print(\"position.|",
        "    print(\"a\", 'position.|",
        // A number.
        "    local size = 12|",
        "    local size = 1.|5",
        // A name that is being declared.
        "    local na|",
        "    local |",
        "    local first, sec|",
        "    for ind|",
        "    for index, va|",
        "    local function he|",
        // A bracket that closes what is not open.
        "    print)(position.|",
    ] {
        assert!(
            matches!(stage.ask(IN_DAMAGE, typed), Outcome::NotProbed),
            "`{typed}` is probed"
        );
    }
    // Outside a function body: header clauses, type annotations, and bare
    // member starts are not probed; declaration initializers ARE probed (Round 15D).
    for (after, typed) in [
        ("var hp: number = 100", "var size: Vect|"),
        ("className Hero", "extends En|"),
        ("end", "|"),
    ] {
        assert!(
            matches!(stage.ask(after, typed), Outcome::NotProbed),
            "`{typed}` after `{after}` is probed"
        );
    }
    assert!(
        matches!(
            stage.ask("var hp: number = 100", "var size: number = Enemy.|"),
            Outcome::Found { .. }
        ),
        "declaration initializer `var size: number = Enemy.|` should be probed"
    );
    // A buffer that holds the marker already.
    let text = HERO.replace(
        "    hp = left\n",
        "    hp = left\n    local __mint_cursor__ = 1\n    position.\n",
    );
    assert!(
        probe::probe(&Request {
            text: &text,
            stem: "Hero",
            line: 11,
            column: 14,
            default_side: Some(Side::Shared),
            files: &[],
            plugins: &stage.plugins,
            packages: &[],
        })
        .is_none()
    );
}

#[test]
fn what_does_not_compile_whatever_stands_at_the_cursor_gives_no_place() {
    let mut stage = stage("broken");
    for typed in [
        // An unknown name before the cursor.
        "    nobody.where.|",
        // A statement that is wrong before the cursor.
        "    local = position.|",
        // A private member of nothing: `amount` is a number, which the
        // compiler does not judge, so this one compiles.
    ] {
        assert!(
            matches!(stage.ask(IN_DAMAGE, typed), Outcome::NoneCompiles(_)),
            "`{typed}` compiles"
        );
    }
}

#[test]
fn among_the_arguments_of_a_call_the_cursor_is_found_too() {
    let mut stage = stage("call");
    let mut failures = vec![];
    for (typed, expected) in [
        // A method of the class is a call on `self`.
        ("    Heal(|", "    self:Heal(|)"),
        ("    Heal(|)", "    self:Heal(|)"),
        ("    self:Heal(|)", "    self:Heal(|)"),
        (
            "    local healed = Heal(|)",
            "    local healed = self:Heal(|)",
        ),
        // A name being typed, and a field as an argument before it.
        ("    Heal(le|)", "    self:Heal(le|)"),
        ("    Heal(le|ft)", "    self:Heal(le|ft)"),
        ("    print(hp, |)", "    print(self.hp, |)"),
        (
            "    print(hp, position.|)",
            "    print(self.hp, self.position.|)",
        ),
        // A number: one word, also with a fraction.
        ("    Heal(12|)", "    self:Heal(12|)"),
        ("    Heal(1|2)", "    self:Heal(1|2)"),
        ("    Heal(1.5|)", "    self:Heal(1.5|)"),
        ("    Heal(1.|)", "    self:Heal(1.|)"),
        ("    Heal(10, 2.25|", "    self:Heal(10, 2.25|)"),
        // A string: the marker stands in it, and it is closed when it is
        // not yet.
        ("    print(\"so|me\")", "    print(\"so|me\")"),
        ("    print(\"|\")", "    print(\"|\")"),
        ("    print(\"so|", "    print(\"so|\")"),
        ("    print('so|", "    print('so|')"),
        ("    print(\"it's\", |", "    print(\"it's\", |)"),
        ("    print(\"a (b\", \"c|", "    print(\"a (b\", \"c|\")"),
        ("    Died:Fire(\"fel|\")", "    self.Died:Fire(\"fel|\")"),
        // A call in a call, and in a condition.
        ("    print(math.max(1, |", "    print(math.max(1, |))"),
        ("    if Heal(|", "    if self:Heal(|) then end"),
        ("    return Heal(|", "    do return self:Heal(|) end"),
        // A project class.
        ("    Enemy.Count(|", "    Enemy.Count(|)"),
        ("    Enemy.new(|)", "    Enemy.new(|)"),
    ] {
        match stage.ask_in_call(IN_DAMAGE, typed) {
            Outcome::Found { place, .. } => {
                let found = shown(&place);
                if found != expected {
                    failures.push(format!("`{typed}`: `{found}`, expected `{expected}`"));
                }
            }
            other => failures.push(format!("`{typed}`: {other:?}")),
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
fn where_no_bracket_is_open_at_the_cursor_no_call_is_probed() {
    let mut stage = stage("no-call");
    for typed in [
        "    Heal(1)|",
        "    Heal|",
        "    |Heal(1)",
        "    hp = le|",
        "    local point = {1, |",
        "    local text = \"Heal(|\"",
        "    -- Heal(|",
        "    Heal(1) -- and Heal(|",
        "    print(1))|",
    ] {
        assert!(
            matches!(stage.ask_in_call(IN_DAMAGE, typed), Outcome::NotProbed),
            "`{typed}`"
        );
    }
    // Outside a function body: closed call or header is not probed; open call in
    // a declaration initializer IS probed for signatureHelp (Round 15D).
    assert!(matches!(
        stage.ask_in_call("var hp: number = 100", "var low: number = math.max(1)|"),
        Outcome::NotProbed
    ));
    assert!(matches!(
        stage.ask_in_call("var hp: number = 100", "var low: number = math.max(1, |"),
        Outcome::Found { .. }
    ));
    // Completion still does not look into numbers and strings.
    for typed in ["    Heal(12|)", "    print(\"so|me\")"] {
        assert!(
            matches!(stage.ask(IN_DAMAGE, typed), Outcome::NotProbed),
            "`{typed}`"
        );
    }
    // A string with a quote of the other kind in it is one string.
    match stage.ask(IN_DAMAGE, "    print(\"it's\", position.|") {
        Outcome::Found { place, .. } => {
            assert_eq!(shown(&place), "    print(\"it's\", self.position.|)");
        }
        other => panic!("{other:?}"),
    }
}
