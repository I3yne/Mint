use std::{fs, path::Path};

#[test]
fn curated_luau_corpus_parses_without_editing_sources() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let list = fs::read_to_string(root.join("tests/corpus/files.txt")).unwrap();
    for path in list
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
    {
        let source = fs::read_to_string(root.join(path)).unwrap();
        if let Err(errors) = full_moon::parse(&source) {
            panic!("parser regression in {path}: {errors:?}");
        }
    }
}
