//! The one place the compiler is allowed to panic on purpose.
//!
//! `clippy::unwrap_used` and `clippy::expect_used` are denied for non-test code
//! (Round 5 M2). A site that genuinely cannot fail — because an earlier stage
//! validated the input, or because the value is data bundled into the binary —
//! says so with `.invariant("...")`, naming the invariant it relies on. Every
//! such site is listed, with the reason it holds, in
//! `docs/PANIC_ALLOWLIST.md`; `scripts/check-panic-allowlist.py` fails the gate
//! when the list and the source disagree.
//!
//! Anything that depends on user input must be a `Diagnostic` instead.
use std::fmt::Debug;

pub trait Invariant<T> {
    /// Unwrap a value that an invariant guarantees is present. `what` names
    /// the invariant; it is what the internal-compiler-error report prints.
    #[track_caller]
    fn invariant(self, what: &'static str) -> T;
}

impl<T> Invariant<T> for Option<T> {
    #[track_caller]
    fn invariant(self, what: &'static str) -> T {
        match self {
            Some(value) => value,
            None => violated(what, None),
        }
    }
}

impl<T, E: Debug> Invariant<T> for Result<T, E> {
    #[track_caller]
    fn invariant(self, what: &'static str) -> T {
        match self {
            Ok(value) => value,
            Err(error) => violated(what, Some(&error)),
        }
    }
}

#[cold]
#[track_caller]
fn violated(what: &str, detail: Option<&dyn Debug>) -> ! {
    match detail {
        Some(detail) => panic!("invariant violated: {what} ({detail:?})"),
        None => panic!("invariant violated: {what}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn present_values_pass_through() {
        assert_eq!(Some(1).invariant("present"), 1);
        assert_eq!(Ok::<_, String>(2).invariant("ok"), 2);
    }

    #[test]
    #[should_panic(expected = "invariant violated: the name of the invariant")]
    fn a_missing_value_names_the_invariant() {
        None::<u8>.invariant("the name of the invariant");
    }

    #[test]
    #[should_panic(expected = "invariant violated: parses (\"bad\")")]
    fn an_error_carries_its_detail() {
        Err::<u8, _>("bad").invariant("parses");
    }
}
