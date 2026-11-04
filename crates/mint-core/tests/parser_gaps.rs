//! Known parser gaps are asserted (not ignored), so a future parser upgrade can
//! detect when they close. The analyzer-oracle checks are in check-slice.sh.
use mint_core::{body::resolve_body, codegen, config::Side};
use std::path::Path;
#[test]
fn known_gap_if_local() {
    let source = include_str!("fixtures/parser-gaps/iflocal.luau");
    assert!(full_moon::parse(source).is_err());
    assert_eq!(
        resolve_body(&format!("\n{source}"), &[], &[], 1).unwrap_err()[0].code,
        "MINT0301"
    );
}
#[test]
fn known_gap_integer_literal() {
    let source = include_str!("fixtures/parser-gaps/integer.luau");
    assert!(full_moon::parse(source).is_err());
    let class = format!("func Test()\n{source}end\n");
    assert_eq!(
        codegen::compile(Path::new("Gap.mint"), &class, Some(Side::Shared))
            .unwrap_err()
            .0[0]
            .code,
        "MINT0301"
    );
}
