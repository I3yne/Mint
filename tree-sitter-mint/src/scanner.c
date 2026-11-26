// External scanner for the Mint grammar.
//
// It recognises the tokens a regular expression cannot: long brackets
// (`[[ ]]`, `[==[ ]==]`) as strings and as comments, and the text inside
// quoted strings, where `--` must not start a comment. It keeps no state and
// calls nothing from the C library, so it builds unchanged for WebAssembly.

#include "tree_sitter/parser.h"

enum TokenType {
    LONG_COMMENT,
    LONG_STRING,
    DOUBLE_QUOTE_CONTENT,
    SINGLE_QUOTE_CONTENT,
    INTERPOLATED_CONTENT,
    ERROR_SENTINEL,
};

void *tree_sitter_mint_external_scanner_create(void) { return NULL; }

void tree_sitter_mint_external_scanner_destroy(void *payload) { (void)payload; }

unsigned tree_sitter_mint_external_scanner_serialize(void *payload, char *buffer) {
    (void)payload;
    (void)buffer;
    return 0;
}

void tree_sitter_mint_external_scanner_deserialize(void *payload, const char *buffer, unsigned length) {
    (void)payload;
    (void)buffer;
    (void)length;
}

static bool is_space(int32_t c) { return c == ' ' || c == '\t' || c == '\n' || c == '\r' || c == '\f' || c == '\v'; }

// Text of a quoted string up to the closing quote, an escape, an
// interpolation or the end of the line. An empty run is not a token.
static bool scan_content(TSLexer *lexer, int32_t quote, bool interpolated) {
    bool any = false;
    while (!lexer->eof(lexer)) {
        int32_t c = lexer->lookahead;
        if (c == quote || c == '\\' || c == '\n' || c == '\r' || (interpolated && c == '{')) {
            break;
        }
        lexer->advance(lexer, false);
        any = true;
    }
    return any;
}

// Consume `[`, any number of `=`, `[`. Returns the number of `=`, or -1.
static int scan_open_bracket(TSLexer *lexer) {
    if (lexer->lookahead != '[') {
        return -1;
    }
    lexer->advance(lexer, false);
    int level = 0;
    while (lexer->lookahead == '=') {
        lexer->advance(lexer, false);
        level++;
    }
    if (lexer->lookahead != '[') {
        return -1;
    }
    lexer->advance(lexer, false);
    return level;
}

// Consume up to and including the closing bracket of the same level.
// An unterminated bracket is not a token: the caller reports no match.
static bool scan_close_bracket(TSLexer *lexer, int level) {
    while (!lexer->eof(lexer)) {
        if (lexer->lookahead != ']') {
            lexer->advance(lexer, false);
            continue;
        }
        lexer->advance(lexer, false);
        int count = 0;
        while (lexer->lookahead == '=') {
            lexer->advance(lexer, false);
            count++;
        }
        if (count == level && lexer->lookahead == ']') {
            lexer->advance(lexer, false);
            return true;
        }
    }
    return false;
}

bool tree_sitter_mint_external_scanner_scan(void *payload, TSLexer *lexer, const bool *valid_symbols) {
    (void)payload;
    // During error recovery every external token is marked valid, including
    // the sentinel that no rule uses. String text is then not trusted.
    bool recovering = valid_symbols[ERROR_SENTINEL];

    if (!recovering) {
        // Inside a quoted string nothing else may match: `"--[[x]]"` is text.
        if (valid_symbols[DOUBLE_QUOTE_CONTENT]) {
            lexer->result_symbol = DOUBLE_QUOTE_CONTENT;
            return scan_content(lexer, '"', false);
        }
        if (valid_symbols[SINGLE_QUOTE_CONTENT]) {
            lexer->result_symbol = SINGLE_QUOTE_CONTENT;
            return scan_content(lexer, '\'', false);
        }
        if (valid_symbols[INTERPOLATED_CONTENT]) {
            lexer->result_symbol = INTERPOLATED_CONTENT;
            return scan_content(lexer, '`', true);
        }
    }

    while (is_space(lexer->lookahead)) {
        lexer->advance(lexer, true);
    }

    if (valid_symbols[LONG_COMMENT] && lexer->lookahead == '-') {
        lexer->advance(lexer, false);
        if (lexer->lookahead != '-') {
            return false;
        }
        lexer->advance(lexer, false);
        int level = scan_open_bracket(lexer);
        if (level < 0 || !scan_close_bracket(lexer, level)) {
            return false;
        }
        lexer->result_symbol = LONG_COMMENT;
        return true;
    }

    if (valid_symbols[LONG_STRING] && lexer->lookahead == '[') {
        int level = scan_open_bracket(lexer);
        if (level < 0 || !scan_close_bracket(lexer, level)) {
            return false;
        }
        lexer->result_symbol = LONG_STRING;
        return true;
    }

    return false;
}
