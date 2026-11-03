use mint_core::{
    config::Side,
    skeleton::{ParsedFile, parse_class, parse_file},
};
use std::path::Path;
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
fn diagnostic_code_fixtures() {
    let fixtures = [
        ("reactive private var x = 1\n", "MINT0101"),
        ("private @ready var x = 1\n", "MINT0101"),
        ("@unknown var x = 1\n", "MINT0120"),
        ("@remote var x = 1\n", "MINT0121"),
        ("@ready local x = 1\n", "MINT0502"),
        ("@ready\n", "MINT0101"),
        ("@server\n@client\nvar x := 1\n", "MINT0904"),
        ("func Foo()\n if true then\nend\n", "MINT0101"),
        ("print('outside')\n", "MINT0102"),
    ];
    for (source, code) in fixtures {
        let error = parse_class(Path::new("Test.mint"), source, Some(Side::Shared)).unwrap_err();
        assert_eq!(error.0[0].code, code, "{source}");
        assert!(error.0[0].span.line > 0);
        assert!(!error.0[0].fix.is_empty());
    }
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
