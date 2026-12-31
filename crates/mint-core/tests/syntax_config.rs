//! Per-project syntax customisation (`mint.toml`): keyword renames and braces.
use mint_core::{
    build::{BuildTarget, Session, build_report},
    diagnostics::Diagnostics,
};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

static NEXT: AtomicUsize = AtomicUsize::new(0);

fn temp(name: &str) -> PathBuf {
    let root = mint_core::paths::canonical(&std::env::temp_dir())
        .unwrap()
        .join(format!(
            "mint-syntax-{name}-{}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("mint.config"),
        "src = src\nout = out\ncache = .mint\nbootstrap = false\ndefaultSide = shared\n",
    )
    .unwrap();
    fs::write(
        root.join("default.project.json"),
        r#"{"name":"T","tree":{"$className":"DataModel","ReplicatedStorage":{"Shared":{"$path":"out/shared"}},
        "ServerScriptService":{"Server":{"$path":"out/server"}},
        "StarterPlayer":{"StarterPlayerScripts":{"Client":{"$path":"out/client"}}}}}"#,
    )
    .unwrap();
    root
}

fn errors(result: mint_core::diagnostics::Result<mint_core::build::BuildReport>) -> Diagnostics {
    match result {
        Ok(_) => Diagnostics::default(),
        Err(errors) => errors,
    }
}

#[test]
fn builds_renamed_keywords_and_braces_with_line_preserved_output() {
    let root = temp("renamed");
    fs::write(
        root.join("mint.toml"),
        r#"
[syntax]
blocks = "braces"

[syntax.keywords]
extends = "inherits"
className = "kind"
tags = "labels"
dynamic = "fluid"
tracked = "tagged_by"
service = "uses"
pooled = "cached"
var = "field"
func = "fn"
private = "hidden"
static = "shared"
reactive = "live"
signal = "event"
on = "when"
enum = "choices"
struct = "shape"
interface = "contract"
has = "owns"
delegates = "forwards"
requires = "needs"
is = "as"
match = "branch"
case = "arm"
before = "prior"
after = "following"
priority = "rank"
server = "srv"
client = "cli"
ready = "prepared"
"#,
    )
    .unwrap();
    let source = "--!strict\n@srv\nkind Hero\nlabels Player {\nfield hp: number = 1\nlive field energy: number = 0\nevent Hurt(amount: number)\n@prepared field greeting: string = \"hi\"\nfn Heal(amount: number): number {\n    hp += amount\n    if hp is Hero then\n        return hp\n    end\n    return hp\n}\nwhen Hurt(amount: number) {\n    hp -= amount\n}\n}\n";
    fs::write(root.join("src/Hero.mint"), source).unwrap();
    let report = build_report(&root, BuildTarget::Lune).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    let generated = fs::read_to_string(root.join("out/server/Hero.luau")).unwrap();
    assert!(generated.contains("Hero"), "{generated}");
    assert!(generated.contains("self.hp += amount"), "{generated}");
    assert!(generated.contains("self.hp -= amount"), "{generated}");
    // The generated file keeps every source line on the same line number.
    assert!(
        generated.lines().count() >= source.lines().count(),
        "generated {} lines, source {} lines",
        generated.lines().count(),
        source.lines().count()
    );
    let (line_index, _) = source
        .lines()
        .enumerate()
        .find(|(_, line)| line.contains("hp += amount"))
        .unwrap();
    assert!(
        generated.lines().nth(line_index).unwrap().contains("hp += amount"),
        "{}\n---\n{generated}",
        generated.lines().nth(line_index).unwrap()
    );
}

#[test]
fn renamed_data_and_interface_files_build_in_braces() {
    let root = temp("data");
    fs::write(
        root.join("mint.toml"),
        "[syntax]\nblocks = \"braces\"\n[syntax.keywords]\nenum = \"choices\"\nstruct = \"shape\"\ninterface = \"contract\"\nfunc = \"fn\"\nsignal = \"event\"\nvar = \"field\"\n",
    )
    .unwrap();
    fs::write(root.join("src/State.mint"), "choices State {\nIdle\nRun\n}\n").unwrap();
    fs::write(
        root.join("src/Health.mint"),
        "shape Health {\namount: number = 1\n}\n",
    )
    .unwrap();
    fs::write(
        root.join("src/Damageable.mint"),
        "contract Damageable {\nfn TakeDamage(amount: number)\nevent Died()\n}\n",
    )
    .unwrap();
    let report = build_report(&root, BuildTarget::Lune).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(report.compiled, 3);
    let generated = fs::read_to_string(root.join("out/shared/Health.luau")).unwrap();
    assert!(generated.contains("export type Health"), "{generated}");
}

#[test]
fn renamed_body_match_and_case_compile() {
    let root = temp("match");
    fs::write(
        root.join("mint.toml"),
        "[syntax.keywords]\nfunc = \"fn\"\nvar = \"field\"\ncase = \"arm\"\nmatch = \"branch\"\nenum = \"choices\"\n",
    )
    .unwrap();
    fs::write(root.join("src/State.mint"), "choices State\nIdle\nRun\nend\n").unwrap();
    let source = "kind Switch\nfield state: State = State.Idle\nfn Label(): string\n    branch state\n    arm State.Idle\n        return \"idle\"\n    arm State.Run\n        return \"run\"\n    end\nend\n";
    // className keyword stays canonical; use it so only renamed words are needed.
    let source = source.replace("kind Switch", "className Switch");
    fs::write(root.join("src/Switch.mint"), &source).unwrap();
    let report = build_report(&root, BuildTarget::Lune).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(report.compiled, 2);
    let generated = fs::read_to_string(root.join("out/shared/Switch.luau")).unwrap();
    assert!(generated.contains("return \"idle\""), "{generated}");
}

#[test]
fn invalid_syntax_config_is_a_located_error() {
    let root = temp("invalid");
    fs::write(
        root.join("mint.toml"),
        "[syntax.keywords]\nvar = \"local\"\n",
    )
    .unwrap();
    fs::write(root.join("src/A.mint"), "className A\n").unwrap();
    let error = build_report(&root, BuildTarget::Lune).unwrap_err();
    assert!(
        error
            .0
            .iter()
            .any(|d| d.file.ends_with("mint.toml") && d.message.contains("reserved Luau")),
        "{:?}",
        error.0
    );
    assert_eq!(error.0[0].span.line, 2);
}

#[test]
fn syntax_is_scoped_to_its_own_project() {
    let first = temp("scope-a");
    let second = temp("scope-b");
    fs::write(
        first.join("mint.toml"),
        "[syntax.keywords]\nvar = \"cat\"\nfunc = \"fn\"\n",
    )
    .unwrap();
    fs::write(
        first.join("src/A.mint"),
        "className A\ncat value: number = 1\nfn Read(): number\nreturn value\nend\n",
    )
    .unwrap();
    // The second project has no mint.toml and uses canonical Mint.
    fs::write(
        second.join("src/B.mint"),
        "className B\nvar value: number = 1\nfunc Read(): number\nreturn value\nend\n",
    )
    .unwrap();
    build_report(&first, BuildTarget::Lune).unwrap_or_else(|e| panic!("first: {e:?}"));
    build_report(&second, BuildTarget::Lune).unwrap_or_else(|e| panic!("second: {e:?}"));
    // Canonical syntax in the second project is untouched.
    let generated = fs::read_to_string(second.join("out/shared/B.luau")).unwrap();
    assert!(generated.contains("self.value"), "{generated}");
    // The first project's rename does not leak into the second: `cat` is not a
    // keyword there, so a file using it fails in the second project.
    fs::write(
        second.join("src/B.mint"),
        "className B\ncat value: number = 1\n",
    )
    .unwrap();
    let error = errors(build_report(&second, BuildTarget::Lune));
    assert!(!error.0.is_empty(), "config must not leak between projects");
}

#[test]
fn diagnostic_columns_map_back_to_renamed_source() {
    let root = temp("columns");
    fs::write(
        root.join("mint.toml"),
        "[syntax.keywords]\nfunc = \"fn\"\nvar = \"field\"\n",
    )
    .unwrap();
    fs::write(
        root.join("src/Hero.mint"),
        "className Hero\nfield hp: number = 1\nfn Heal()\n    return Missing.Value()\nend\n",
    )
    .unwrap();
    let errors = errors(build_report(&root, BuildTarget::Lune));
    let diagnostic = errors
        .0
        .iter()
        .find(|d| d.code == "MINT0320")
        .unwrap_or_else(|| panic!("{:?}", errors.0));
    assert_eq!(diagnostic.span.line, 4);
    // The error points at `Missing` on the original line.
    assert!(
        diagnostic.span.column >= 12,
        "column {}",
        diagnostic.span.column
    );
}

#[test]
fn session_check_and_build_share_the_syntax_config_and_clear_memo() {
    let root = temp("session");
    fs::write(
        root.join("mint.toml"),
        "[syntax.keywords]\nfunc = \"fn\"\n",
    )
    .unwrap();
    fs::write(
        root.join("src/Hero.mint"),
        "className Hero\nfn Go(): number\n    return 1\nend\n",
    )
    .unwrap();
    let mut session = Session::new(&root, BuildTarget::Lune, None);
    let check = session.check(None).ok().expect("check finished");
    assert!(!check.failed, "{:?}", check.diagnostics);
    // Editing mint.toml invalidates the session memo.
    fs::write(
        root.join("mint.toml"),
        "[syntax.keywords]\nfunc = \"go\"\n",
    )
    .unwrap();
    let check = session.check(None).ok().expect("check finished");
    assert!(check.failed, "old keyword 'fn' must no longer be a keyword");
}
