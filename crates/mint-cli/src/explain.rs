//! `mint explain <code>`: the catalog entry for one diagnostic code.
use mint_core::catalog::{self, Certainty};

/// The text `mint explain` prints for `code`.
pub fn text(code: &str) -> Result<String, String> {
    let entry = catalog::entry(code)
        .ok_or_else(|| format!("unknown diagnostic code '{code}'; see docs/ERRORS.md"))?;
    let mut out = format!(
        "{} — {}\n\n{}\n\nExample:\n{}\n\nCertainty: {}\n  {}\n",
        entry.code,
        entry.title,
        entry.explanation,
        entry.example,
        entry.certainty.as_str(),
        entry.reason
    );
    if entry.certainty == Certainty::Definite {
        out.push_str(&format!("\nFix: {}", entry.fix));
    } else {
        // Not sure what is wrong, so no instruction: the causes, and the
        // reader decides.
        out.push_str("\nPossible causes (Mint cannot tell which applies; check each):");
        for cause in &entry.causes {
            out.push_str(&format!("\n  - {cause}"));
        }
    }
    Ok(out)
}

pub fn run(code: &str) -> Result<(), String> {
    println!("{}", text(code)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_definite_code_shows_its_certainty_reason_and_fix() {
        let text = text("MINT0314").unwrap();
        assert!(
            text.contains("Certainty: definite\n  Mint checked a rule"),
            "{text}"
        );
        assert!(
            text.contains("\nFix: Call super.Method(...) with dot syntax."),
            "{text}"
        );
        assert!(!text.contains("Possible causes"), "{text}");
    }

    #[test]
    fn an_uncertain_code_shows_causes_and_no_fix() {
        for (code, certainty) in [("MINT0320", "probable"), ("MINT1214", "possible")] {
            let text = text(code).unwrap();
            assert!(
                text.contains(&format!("Certainty: {certainty}\n  ")),
                "{text}"
            );
            assert!(
                text.contains(
                    "Possible causes (Mint cannot tell which applies; check each):\n  - "
                ),
                "{text}"
            );
            assert!(!text.contains("Fix:"), "{text}");
        }
    }

    #[test]
    fn every_catalog_code_explains() {
        for entry in catalog::entries() {
            let text = text(&entry.code).unwrap();
            assert!(text.starts_with(&entry.code) && text.contains("Certainty: "));
        }
        assert!(text("NOT-A-CODE").is_err());
    }
}
