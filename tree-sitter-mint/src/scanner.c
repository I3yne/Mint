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
    MEMBER_NAME,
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

// True when `word` (length `length`) is a word that starts a Mint member
// declaration and so must not be read as the name of the previous one.
static bool is_member_keyword(const char *word, int length) {
    static const char *const words[] = {
        "func", "var", "signal", "on", "has", "requires",
        "enum", "struct", "interface",
    };
    for (unsigned i = 0; i < sizeof(words) / sizeof(words[0]); i++) {
        int j = 0;
        while (j < length && words[i][j] && words[i][j] == word[j]) {
            j++;
        }
        if (j == length && words[i][j] == '\0') {
            return true;
        }
    }
    return false;
}

static bool is_luau_keyword(const char *word, int length) {
    static const char *const words[] = {
        "and", "break", "do", "else", "elseif", "end", "false", "for",
        "function", "if", "in", "local", "nil", "not", "or", "repeat",
        "return", "then", "true", "until", "while",
    };
    for (unsigned i = 0; i < sizeof(words) / sizeof(words[0]); i++) {
        int j = 0;
        while (j < length && words[i][j] && words[i][j] == word[j]) {
            j++;
        }
        if (j == length && words[i][j] == '\0') {
            return true;
        }
    }
    return false;
}

// A member declaration's name. A word that starts a new declaration (or a
// Luau keyword such as `end`) at the start of a new line is not accepted, so
// an unfinished `var` or `func` recovers at the next line instead of taking
// its keyword as a name. The same words on the same line stay ordinary
// member names (`func on()`).
static bool scan_member_name(TSLexer *lexer) {
    bool new_line = false;
    while (is_space(lexer->lookahead)) {
        if (lexer->lookahead == '\n' || lexer->lookahead == '\r') {
            new_line = true;
        }
        lexer->advance(lexer, true);
    }
    int32_t c = lexer->lookahead;
    if (!((c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') || c == '_')) {
        return false;
    }
    bool at_start = new_line || lexer->get_column(lexer) == 0;
    char word[16];
    int length = 0;
    bool overflow = false;
    while (true) {
        c = lexer->lookahead;
        if (!((c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') ||
              (c >= '0' && c <= '9') || c == '_')) {
            break;
        }
        if (length < (int)sizeof(word) - 1) {
            word[length++] = (char)c;
        } else {
            overflow = true;
        }
        lexer->advance(lexer, false);
    }
    if (!overflow && at_start &&
        (is_member_keyword(word, length) || is_luau_keyword(word, length))) {
        return false;
    }
    lexer->mark_end(lexer);
    return true;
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

    if (valid_symbols[MEMBER_NAME] && scan_member_name(lexer)) {
        lexer->result_symbol = MEMBER_NAME;
        return true;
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
