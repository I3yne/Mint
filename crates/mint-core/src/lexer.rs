//! Lossless lexical input for Mint's contextual skeleton parser.
//!
//! Keywords are not reserved here. Consumers decide whether a word is active
//! from its position, so `obj.match` and `local on = 1` remain ordinary Luau.
use crate::diagnostics::{Diagnostic, Diagnostics, Result, Span};
use full_moon::{
    LuaVersion,
    tokenizer::{Lexer, LexerResult, TokenKind},
};
use std::{collections::BTreeSet, path::Path, sync::OnceLock};

#[derive(Clone, Debug)]
pub struct Token<'a> {
    pub text: &'a str,
    pub kind: TokenKind,
    pub span: Span,
    pub trivia: bool,
}

pub fn tokenize<'a>(path: &Path, source: &'a str) -> Result<Vec<Token<'a>>> {
    let (tokens, errors) = match Lexer::new(source, LuaVersion::luau()).collect() {
        LexerResult::Ok(tokens) => (tokens, vec![]),
        LexerResult::Recovered(tokens, errors) => (tokens, errors),
        LexerResult::Fatal(errors) => (vec![], errors),
    };
    if !errors.is_empty() {
        return Err(Diagnostics(
            errors
                .into_iter()
                .map(|error| {
                    let (start, end) = error.range();
                    Diagnostic::error(
                        "MINT0102",
                        path,
                        source,
                        Span::new(source, start.bytes(), end.bytes()),
                        format!("invalid token: {}", error.error()),
                        "correct the unterminated string, comment, or invalid character",
                    )
                })
                .collect(),
        ));
    }
    Ok(tokens
        .into_iter()
        .map(|token| {
            let start = token.start_position().bytes();
            let end = token.end_position().bytes();
            Token {
                text: &source[start..end],
                kind: token.token_kind(),
                span: Span::new(source, start, end),
                trivia: token.token_type().is_trivia(),
            }
        })
        .collect())
}

/// The generated keyword data is shared with the extension and other tooling.
pub fn is_contextual_keyword(word: &str) -> bool {
    static WORDS: OnceLock<BTreeSet<String>> = OnceLock::new();
    WORDS
        .get_or_init(|| {
            let json: serde_json::Value =
                serde_json::from_str(include_str!("../../../data/keywords.json"))
                    .expect("generated keyword data must be valid JSON");
            [
                "headers",
                "declarations",
                "body",
                "order",
                "annotations",
                "reservedPluginAnnotations",
            ]
            .into_iter()
            .filter_map(|key| json.get(key).and_then(|value| value.as_array()))
            .flatten()
            .filter_map(|value| value.as_str())
            .map(str::to_owned)
            .collect()
        })
        .contains(word)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retains_trivia_and_contextual_identifiers() {
        let source = "--!strict\n@client\nvar name := `on={obj.match}` -- comment\n";
        let tokens = tokenize(Path::new("Test.mint"), source).unwrap();
        assert_eq!(tokens.iter().map(|t| t.text).collect::<String>(), source);
        assert!(tokens.iter().any(|t| t.text == "match" && t.span.line == 3));
        assert!(is_contextual_keyword("match"));
        assert!(!is_contextual_keyword("ordinary"));
    }
    #[test]
    fn reports_unclosed_string() {
        let source = "var x = \"oops\n";
        let errors = tokenize(Path::new("Test.mint"), source).unwrap_err();
        assert_eq!(errors.0[0].code, "MINT0102");
        assert_eq!(errors.0[0].span.line, 1);
    }
}
