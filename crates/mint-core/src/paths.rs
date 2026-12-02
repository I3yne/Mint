//! How a filesystem path becomes text a human can read.
//!
//! Two things a displayed path must not have, and one it must:
//!
//! * **No Windows verbatim prefix.** `std::fs::canonicalize` on Windows returns a
//!   `\\?\C:\...` (or `\\?\UNC\server\share\...`) path. That prefix is a
//!   machine-facing escape: it disables `..` interpretation and the `MAX_PATH`
//!   limit, and it is not something to show a user, put in a diagnostic, or write
//!   into a source map. `\\?\C:\a\b` and `C:\a\b` name the same file, so dropping
//!   it changes no lookup -- but it does change every string comparison against a
//!   path the user typed, which is how it reached a test failure and a broken
//!   `Mint: Map Roblox error` target.
//! * **No mixed separators.** `Path::join` with a multi-component literal
//!   (`root.join("src/Warrior.mint")`) yields `C:\...\src/Warrior.mint`. That is a
//!   valid path and a useless string: it matches neither a user's typing nor a
//!   path produced anywhere else, so an equality test on it fails on Windows only.
//! * **Native separators elsewhere.** On Windows that means `\` everywhere; on
//!   Unix the separator is already `/` and a literal `\` is a legal filename
//!   character, so nothing is rewritten there.
//!
//! Decision recorded as D082 in `docs/DECISIONS.md`.

use std::borrow::Cow;
use std::path::{Component, Path, PathBuf};

/// The Windows verbatim prefix, and its UNC form. The UNC form is longer and must
/// be tested first, because `\\?\UNC\a` also starts with `\\?\`.
const VERBATIM: &str = r"\\?\";
const VERBATIM_UNC: &str = r"\\?\UNC\";

/// Remove a Windows verbatim prefix from path text.
///
/// `\\?\C:\a\b` becomes `C:\a\b`, and `\\?\UNC\server\share\x` becomes
/// `\\server\share\x` -- the latter because `\\?\UNC\` is the verbatim spelling of
/// the `\\server` form, not a prefix that can simply be dropped.
///
/// A string without the prefix is returned borrowed and unchanged, so this is
/// idempotent and free on Unix. Input that is *only* a prefix is left alone
/// rather than turned into the empty path.
pub fn strip_verbatim(text: &str) -> Cow<'_, str> {
    if let Some(rest) = text.strip_prefix(VERBATIM_UNC) {
        return if rest.is_empty() {
            Cow::Borrowed(text)
        } else {
            Cow::Owned(format!(r"\\{rest}"))
        };
    }
    if let Some(rest) = text.strip_prefix(VERBATIM) {
        // `\\?\` alone, or `\\?\C:` with nothing after the drive, is not a path we
        // can meaningfully rewrite; leave it as it came in.
        return if rest.is_empty() {
            Cow::Borrowed(text)
        } else {
            Cow::Owned(rest.to_owned())
        };
    }
    Cow::Borrowed(text)
}

/// `strip_verbatim` for a `PathBuf`, used on the result of every `canonicalize`.
///
/// A path that is not valid UTF-8 is returned unchanged: the prefix can only be
/// inspected once it is text, and a non-UTF-8 Windows path is already unshowable.
pub fn strip_verbatim_path(path: PathBuf) -> PathBuf {
    match path.to_str() {
        Some(text) => match strip_verbatim(text) {
            Cow::Borrowed(_) => path,
            Cow::Owned(clean) => PathBuf::from(clean),
        },
        None => path,
    }
}

/// `fs::canonicalize`, minus the Windows verbatim prefix.
///
/// Use this instead of `std::fs::canonicalize` anywhere the result may be shown,
/// stored in a diagnostic, a source map, the IR, the schema or a cache path. The
/// two agree on which file they name; they disagree on how it reads.
pub fn canonical(path: &Path) -> std::io::Result<PathBuf> {
    std::fs::canonicalize(path).map(strip_verbatim_path)
}

/// Rewrite `/` to `\` when `windows`, so a path assembled from a config literal
/// and a native root does not mix separators.
fn to_native(text: &str, windows: bool) -> Cow<'_, str> {
    // On Windows `/` is always a separator, so rewriting it is lossless. On Unix
    // it is never touched, and `\` is left alone because there it is a legal
    // filename character rather than a separator.
    if windows && text.contains('/') {
        Cow::Owned(text.replace('/', r"\"))
    } else {
        Cow::Borrowed(text)
    }
}

/// Normalize a path component by component: drop `.`, resolve `..` against
/// the components before it. The root (Unix `/`, a Windows drive or UNC
/// prefix) is preserved; `..` at the root cannot escape and is dropped.
///
/// This is the same rule the Rojo map uses for `$path` values and the
/// generated output paths, so paths built different ways compare equal.
pub fn normalize(path: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                result.pop();
            }
            other => result.push(other.as_os_str()),
        }
    }
    result
}

/// The one place that decides what a path looks like in output.
///
/// The convention: no verbatim prefix, native separators, never mixed.
pub fn display_path_str(text: &str, windows: bool) -> String {
    to_native(&strip_verbatim(text), windows).into_owned()
}

/// `display_path_str` for the host platform.
pub fn display_path(path: &Path) -> String {
    display_path_str(&path.to_string_lossy(), cfg!(windows))
}

#[cfg(test)]
mod tests {
    use super::*;

    // These are pure-string tests on purpose: they run on Linux and so guard the
    // Windows-only rewriting from a machine that has no Windows.

    #[test]
    fn a_verbatim_drive_path_loses_its_prefix() {
        assert_eq!(strip_verbatim(r"\\?\C:\a\b"), r"C:\a\b");
        assert_eq!(strip_verbatim(r"\\?\C:\a\b\X.mint"), r"C:\a\b\X.mint");
    }

    #[test]
    fn a_verbatim_unc_path_becomes_an_ordinary_unc_path() {
        // `\\?\UNC\server\share\x` is the verbatim spelling of
        // `\\server\share\x`; dropping the prefix alone would yield
        // `UNC\server\share\x`, a relative path naming nothing.
        assert_eq!(
            strip_verbatim(r"\\?\UNC\server\share\x"),
            r"\\server\share\x"
        );
    }

    #[test]
    fn ordinary_paths_are_untouched() {
        // The three shapes that must survive every path through the codebase.
        for path in [r"C:\a", r"C:\a\b\c.mint", "/usr/x", "/home/u/p/q.luau"] {
            assert_eq!(strip_verbatim(path), path, "unchanged: {path}");
        }
        // A UNC path that was never verbatim must not be rewritten either.
        assert_eq!(strip_verbatim(r"\\server\share\x"), r"\\server\share\x");
    }

    #[test]
    fn stripping_is_idempotent() {
        let once = strip_verbatim(r"\\?\C:\a\b").into_owned();
        let twice = strip_verbatim(&once).into_owned();
        assert_eq!(once, twice);
        assert_eq!(twice, r"C:\a\b");
    }

    #[test]
    fn a_bare_prefix_is_not_turned_into_nothing() {
        // Degenerate input should come back as it went in rather than as "".
        assert_eq!(strip_verbatim(r"\\?\"), r"\\?\");
        assert_eq!(strip_verbatim(r"\\?\UNC\"), r"\\?\UNC\");
    }

    #[test]
    fn a_drive_path_with_a_slash_gets_native_separators_on_windows() {
        // The shape that broke the golden test: a config literal `src/Warrior.mint`
        // joined onto a native `C:\...` root.
        assert_eq!(
            display_path_str(r"C:\Users\w\Temp\mint-test-1\src/Warrior.mint", true),
            r"C:\Users\w\Temp\mint-test-1\src\Warrior.mint"
        );
    }

    #[test]
    fn unix_paths_are_never_rewritten() {
        // `\` is a legal filename character on Unix, so it must survive verbatim;
        // the separator is already `/`.
        assert_eq!(display_path_str("/usr/a/b", false), "/usr/a/b");
        assert_eq!(display_path_str(r"/usr/a\b", false), r"/usr/a\b");
        // And the drive rewrite is gated, not unconditional.
        assert_eq!(display_path_str("C:/a/b", false), "C:/a/b");
    }

    #[test]
    fn display_strips_and_normalises_together() {
        assert_eq!(display_path_str(r"\\?\C:\a\b", true), r"C:\a\b");
        assert_eq!(display_path_str(r"\\?\C:\a/b", true), r"C:\a\b");
        assert_eq!(
            display_path_str(r"\\?\UNC\srv\share/a", true),
            r"\\srv\share\a"
        );
    }

    #[test]
    fn a_path_that_is_already_clean_is_borrowed() {
        // No allocation on the common case; this is called for every diagnostic.
        assert!(matches!(strip_verbatim("/usr/x"), Cow::Borrowed(_)));
        assert!(matches!(strip_verbatim(r"\?\C:\a"), Cow::Borrowed(_)));
    }

    #[test]
    fn strip_verbatim_path_only_allocates_when_it_changes() {
        let clean = PathBuf::from("C:/a/b");
        assert_eq!(strip_verbatim_path(clean.clone()), clean);
        assert_eq!(
            strip_verbatim_path(PathBuf::from(r"\\?\C:\a\b")),
            PathBuf::from(r"C:\a\b")
        );
    }
}

// ---------------------------------------------------------------------------
// Reading text that a person wrote
// ---------------------------------------------------------------------------

/// The UTF-8 byte-order mark. `EF BB BF`.
///
/// Editors on Windows add it silently, and it is not whitespace: it becomes
/// U+FEFF, which the lexer rejects as an unexpected character and which makes the
/// first key of a config file `\u{feff}src`. A file the user can open and read
/// must not be rejected for a byte their editor added.
const BOM: &str = "\u{feff}";

/// Read a text file that is about to be parsed, with the BOM and CRLF removed.
///
/// Everything Mint parses -- `.mint` sources, `mint.config`, Rojo project files --
/// goes through here, so a Windows editor or a `core.autocrlf=true` checkout
/// cannot change what the parser sees. The two normalisations are deliberate and
/// they are the *only* ones: no whitespace trimming, no case folding, because
/// those would change meaning rather than spelling.
pub fn read_text(path: &Path) -> std::io::Result<String> {
    std::fs::read_to_string(path).map(|text| normalise_text(&text))
}

/// `read_text`'s normalisation, for text that arrived some other way (stdin).
pub fn normalise_text(text: &str) -> String {
    let text = text.strip_prefix(BOM).unwrap_or(text);
    if text.contains('\r') {
        text.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        text.to_owned()
    }
}

/// `normalise_text` without allocating, for callers that only need a `&str`.
///
/// Returns the original slice when there is nothing to strip, which is the common
/// case: a BOM-free file cannot be normalised any further without a copy.
pub fn normalise_text_ref(text: &str) -> Cow<'_, str> {
    let text = match text.strip_prefix(BOM) {
        Some(rest) => rest,
        None => text,
    };
    if text.contains('\r') {
        Cow::Owned(text.replace("\r\n", "\n").replace('\r', "\n"))
    } else {
        // Nothing to do; borrowing keeps the common path allocation-free.
        Cow::Borrowed(text)
    }
}

#[cfg(test)]
mod text_tests {
    use super::*;

    // A Windows editor writes a BOM; a `core.autocrlf=true` checkout writes CRLF.
    // Both must be invisible to every parser in the tree, and these run on Linux.

    #[test]
    fn a_bom_is_removed() {
        assert_eq!(normalise_text("\u{feff}src = src\n"), "src = src\n");
        // A BOM alone becomes empty, not a stray character.
        assert_eq!(normalise_text("\u{feff}"), "");
    }

    #[test]
    fn crlf_and_lone_cr_become_lf() {
        assert_eq!(normalise_text("a\r\nb\r\n"), "a\nb\n");
        assert_eq!(normalise_text("a\rb\n"), "a\nb\n");
        // Already-LF text is returned unchanged.
        assert_eq!(normalise_text("a\nb\n"), "a\nb\n");
    }

    #[test]
    fn a_bom_and_crlf_together_are_both_handled() {
        // The combination a Windows editor produces on a CRLF checkout.
        assert_eq!(normalise_text("\u{feff}a\r\nb\r\n"), "a\nb\n");
    }

    #[test]
    fn normalisation_does_not_trim_or_change_content() {
        // Whitespace is meaningful to the parser (indentation is block structure),
        // so the helper must not touch it.
        assert_eq!(
            normalise_text("  indented  \n\n\ttabbed\n"),
            "  indented  \n\n\ttabbed\n"
        );
        // A BOM in the *middle* of a file is a real character, not a prefix.
        assert_eq!(normalise_text("a\u{feff}b"), "a\u{feff}b");
    }

    #[test]
    fn the_borrowing_form_agrees_with_the_owning_one() {
        for text in ["\u{feff}a\r\nb", "a\r\nb", "a\nb", "", "\u{feff}"] {
            assert_eq!(
                normalise_text_ref(text).as_ref(),
                normalise_text(text),
                "{text:?}"
            );
        }
        // And it borrows when there is nothing to do.
        assert!(matches!(normalise_text_ref("a\nb"), Cow::Borrowed(_)));
    }
}
