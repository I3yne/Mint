//! Known parser gaps are environment-dependent: which full-moon build is
//! linked decides whether a fixture parses. (The published crates.io 3.0.0
//! tree accepts `if local`; an earlier 3.0.0-stamped git revision used by
//! the sandbox's offline vendor fallback did not. See docs/parser-gaps.md.)
//! Each test therefore asserts the MINT0301 gate only while the parser in
//! use still rejects the fixture. Once the parser accepts it, the gap is
//! closed on this parser and the test passes without requiring rejection.
//! The analyzer-oracle checks are in check-slice.sh.
use mint_core::{body::resolve_body, codegen, config::Side};
use std::path::Path;
#[test]
fn known_gap_if_local() {
    let source = include_str!("fixtures/parser-gaps/iflocal.luau");
    if full_moon::parse(source).is_ok() {
        println!("gap closed on this parser: if-local is accepted");
        return;
    }
    assert_eq!(
        resolve_body(&format!("\n{source}"), &[], &[], 1).unwrap_err()[0].code,
        "MINT0301"
    );
}
#[test]
fn known_gap_integer_literal() {
    let source = include_str!("fixtures/parser-gaps/integer.luau");
    if full_moon::parse(source).is_ok() {
        println!("gap closed on this parser: integer literal suffixes are accepted");
        return;
    }
    let class = format!("func Test()\n{source}end\n");
    assert_eq!(
        codegen::compile(Path::new("Gap.mint"), &class, Some(Side::Shared))
            .unwrap_err()
            .0[0]
            .code,
        "MINT0301"
    );
}
