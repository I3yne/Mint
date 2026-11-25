//! Shared diagnostic catalog used by the CLI and generated documentation.
use mint_core::invariant::Invariant;
use serde::Deserialize;

#[derive(Deserialize)]
struct Explanation {
    code: String,
    title: String,
    explanation: String,
    fix: String,
    example: String,
}

pub fn run(code: &str) -> Result<(), String> {
    let entries: Vec<Explanation> = serde_json::from_str(include_str!("../../../data/errors.json"))
        .invariant("bundled diagnostic catalog must be valid");
    let entry = entries
        .iter()
        .find(|entry| entry.code == code)
        .ok_or_else(|| format!("unknown diagnostic code '{code}'; see docs/ERRORS.md"))?;
    println!(
        "{} — {}\n\n{}\n\nExample:\n{}\n\nFix: {}",
        entry.code, entry.title, entry.explanation, entry.example, entry.fix
    );
    Ok(())
}
