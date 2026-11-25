use mint_core::{
    config::Side,
    skeleton::{ParsedFile, parse_class, parse_file},
};
use std::path::Path;

/// Where a diagnostic must point.
///
/// * `At("text")` — the source line containing `text`, which must occur on
///   exactly one line of the fixture, so a drifted fixture fails here rather
///   than silently asserting the wrong line.
/// * `Line(n)` — an explicit one-based line.
#[derive(Clone, Copy)]
enum Where {
    At(&'static str),
    Line(usize),
}

use Where::{At, Line};

impl Where {
    fn resolve(self, source: &str) -> usize {
        match self {
            Where::At(text) => {
                let hits: Vec<usize> = source
                    .lines()
                    .enumerate()
                    .filter(|(_, line)| line.contains(text))
                    .map(|(index, _)| index + 1)
                    .collect();
                assert_eq!(
                    hits.len(),
                    1,
                    "anchor {text:?} must occur on exactly one line of the fixture, found {hits:?} in {source:?}"
                );
                hits[0]
            }
            Where::Line(line) => line,
        }
    }
}

fn check(source: &str, code: &str, where_: Where) {
    let error = parse_class(Path::new("Test.mint"), source, Some(Side::Shared)).unwrap_err();
    let found = &error.0[0];
    assert_eq!(found.code, code, "{source:?}");
    assert!(
        found.obeys_honesty_rule(),
        "{code}: fix or causes: {source:?}"
    );
    let expected = where_.resolve(source);
    assert_eq!(
        found.span.line, expected,
        "{code} must point at line {expected} of {source:?}, got line {} column {}",
        found.span.line, found.span.column
    );
}

/// One fixture per front-end diagnostic code, each asserting that the reported
/// position maps back to the `.mint` line that caused it. Codes whose location
/// is deliberately anchored to the first line (`MINT0905`) pass `Line(1)`.
///
/// `docs/ERRORS.md` lists the codes that do not have a fixture here yet.
#[test]
fn diagnostic_code_fixtures() {
    let fixtures = [
        // A bare keyword before a field is not a Luau modifier Mint understands.
        (
            "MINT0101",
            "reactive private",
            "reactive private var x = 1\n",
            At("reactive private"),
        ),
        (
            "MINT0101",
            "annotation before modifier",
            "private @ready var x = 1\n",
            At("private @ready"),
        ),
        (
            "MINT0120",
            "unknown",
            "@unknown var x = 1\n",
            At("@unknown"),
        ),
        ("MINT0121", "remote", "@remote var x = 1\n", At("@remote")),
        // @ready is a field annotation; the error points at the `local` line.
        (
            "MINT0502",
            "local",
            "@ready local x = 1\n",
            At("local x = 1"),
        ),
        // A dangling annotation is reported at end of file, which is where it
        // would have found its declaration.
        ("MINT0101", "bare annotation", "@ready\n", Line(2)),
        // Reported on the second annotation, which is the repeated one.
        (
            "MINT0904",
            "two sides",
            "@server\n@client\nvar x := 1\n",
            Line(2),
        ),
        (
            "MINT0101",
            "unclosed if",
            "func Foo()\n if true then\nend\n",
            At("func Foo"),
        ),
        (
            "MINT0102",
            "top-level call",
            "print('outside')\n",
            At("print('outside')"),
        ),
    ];
    // Each row names its own failure, so a bad fixture points at the row.
    for (code, tag, source, where_) in fixtures {
        let error = parse_class(Path::new("Test.mint"), source, Some(Side::Shared)).unwrap_err();
        assert_eq!(error.0[0].code, code, "{tag}: {source:?}");
        assert!(error.0[0].obeys_honesty_rule(), "{tag}: fix or causes");
        let expected = where_.resolve(source);
        assert_eq!(
            error.0[0].span.line, expected,
            "{tag}: must point at line {expected} of {source:?}"
        );
    }
}

/// A multi-line fixture: the diagnostic must land on the *later* line, not on
/// the class header, which is the regression this asserts against.
#[test]
fn diagnostic_location_follows_the_offending_line_not_the_header() {
    check(
        "className Sample\n\n@unknown var x = 1\n",
        "MINT0120",
        Where::Line(3),
    );
    check(
        "className Sample\n@ready local x = 1\n",
        "MINT0502",
        Where::Line(2),
    );
}

/// A class with no side and no `defaultSide` is reported at the top of the file
/// (`Span::new(source, 0, 0)`), regardless of how long the file is.
///
/// `Span::new` derives the line and column from the text *before* `start`, so an
/// empty span at offset 0 reports line 1, column 1.
#[test]
fn missing_side_is_reported_at_the_first_line() {
    let source = "--!strict\n\nclassName Sample\n\nvar x := 1\n";
    let error = parse_class(Path::new("Sample.mint"), source, None).unwrap_err();
    assert_eq!(error.0[0].code, "MINT0905");
    assert_eq!((error.0[0].span.line, error.0[0].span.column), (1, 1));
}

#[test]
fn nested_blocks_contextual_keywords_and_annotations() {
    let source = include_str!("fixtures/nested.mint");
    let parsed = parse_class(Path::new("Wanderer.mint"), source, Some(Side::Shared)).unwrap();
    assert!(parsed.header.schema.fields[0].ready);
    assert!(parsed.header.schema.fields[0].reactive);
    assert!(parsed.header.schema.fields[0].private);
    assert_eq!(parsed.functions.len(), 1);
    assert!(source[parsed.functions[0].body.clone()].contains("obj.match"));
}
#[test]
fn data_file_dispatch_and_spans() {
    let parsed = parse_file(
        Path::new("State.mint"),
        "--!strict\nenum State\n Idle\n Run\nend\n",
        Some(Side::Shared),
    )
    .unwrap();
    match parsed {
        ParsedFile::Data(d) => {
            assert_eq!(d.members.len(), 2);
            assert_eq!(d.members[0].span.line, 3)
        }
        _ => panic!("expected enum"),
    }
}

#[test]
fn plugin_annotations_followed_by_ready_are_field_annotations() {
    use mint_core::plugins::PluginSet;
    let plugins = PluginSet::load(Path::new("."), &["replication".into()]).unwrap();
    for source in [
        "@server\nclassName Sample\n@replicated @ready var hp: number = 1\n",
        "@server\nclassName Sample\n@ready @replicated var hp: number = 1\n",
    ] {
        let parsed = mint_core::skeleton::parse_class_with_plugins(
            Path::new("Sample.mint"),
            source,
            Some(Side::Shared),
            &plugins,
        )
        .unwrap();
        let field = &parsed.header.schema.fields[0];
        assert!(field.ready);
        assert!(field.annotations.iter().any(|a| a == "replicated"));
        assert!(
            !parsed
                .header
                .schema
                .annotations
                .iter()
                .any(|a| a == "replicated")
        );
    }
    let source =
        "@server\n@replicated(rate = 10)\nclassName Sample\n@replicated var hp: number = 1\n";
    let parsed = mint_core::skeleton::parse_class_with_plugins(
        Path::new("Sample.mint"),
        source,
        Some(Side::Shared),
        &plugins,
    )
    .unwrap();
    assert!(
        parsed
            .header
            .schema
            .annotations
            .iter()
            .any(|a| a == "replicated")
    );
    assert!(
        parsed.header.schema.fields[0]
            .annotations
            .iter()
            .any(|a| a == "replicated")
    );
}
