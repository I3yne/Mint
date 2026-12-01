#!/usr/bin/env python3
"""Generate Mint TextMate keywords from the compiler's canonical keyword data."""
import argparse, json, pathlib, re, sys
root = pathlib.Path(__file__).resolve().parents[1]
data = json.loads((root / 'data/keywords.json').read_text())
def pattern(keys):
    words = sorted({word for key in keys for word in data[key]}, key=lambda s: (-len(s), s))
    return r'\b(?:' + '|'.join(map(re.escape, words)) + r')\b'
MODIFIERS = 'private|static|reactive|override'
BS = '\\'
def declaration(modifiers, keyword):
    """Shield one Mint member declaration from the embedded Luau grammar.

    Luau opens a `type_annotation` region on a bare `:` and closes it only at
    `)`, `=`, `;`, end-of-line, `return` or `end`. On a Mint declaration that
    region outlives the line: `signal Hit(amount: number)` or
    `func Go(a: number)` leaves it open, so the *next* members tokenize as Luau
    variables (the reported "colours stop after a signal") instead of Mint
    keywords. Wrapping the declaration line in its own region ends a pending
    annotation at the newline, whatever the embedded grammar was doing.

    `begin` is zero-width: it only asserts that a declaration starts here, so it
    consumes no text and the region's own patterns scope every word. A
    consuming `begin` would swallow the member keyword (`beginCaptures` is
    ignored on this tokenizer path), and hiding the keyword from the later
    rules is exactly what made it lose its colour.
    """
    prefix = f'(?:(?:{modifiers}){BS}s+)?' if modifiers else ''
    word = keyword if '|' not in keyword else f'(?:{keyword})'
    return {
        'name': 'meta.declaration.mint',
        'begin': f'^(?={BS}s*{prefix}{word}{BS}b)',
        'end': r'(?=\n)|\z',
        'patterns': DECLARATION_BODY(keyword),
    }

def DECLARATION_BODY(keyword):
    word = keyword if '|' not in keyword else f'(?:{keyword})'
    return [
        {'include': '#comments'}, {'include': '#strings'},
        {'name': 'storage.modifier.mint', 'match': rf'{BS}b(?:{MODIFIERS}){BS}b'},
        {'name': 'keyword.control.mint', 'match': rf'{BS}b(?:{word}){BS}b'},
        {'name': 'entity.name.function.mint',
         'match': rf'(?<={BS}b(?:{word}|{MODIFIERS})){BS}*{BS}s*[A-Za-z_][A-Za-z0-9_]*'},
        {'name': 'support.type.luau',
         'match': rf'{BS}b(?:number|string|boolean|nil|any|unknown|never){BS}b'},
        {'name': 'constant.numeric.luau', 'match': rf'{BS}b(?:0[xX][0-9a-fA-F]+|{BS}d+(?:{BS}.{BS}d+)?){BS}b'},
    ]

grammar = {
    'name': 'Mint', 'scopeName': 'source.mint',
    'patterns': [
        {'include': '#comments'}, {'include': '#strings'},
        # Annotation arguments (`@remote(to = all)`, `@limit count min=1`) are
        # part of the annotation line, not Luau expression syntax, so they are
        # claimed whole before the embedded grammar sees them.
        {'name':'meta.annotation.mint','match':r'(@[A-Za-z_][A-Za-z0-9_]*)(\()([^)\n]*)(\))',
         'captures':{'1':{'name':'storage.modifier.annotation.mint'},
                     '2':{'name':'punctuation.section.parens.begin.mint'},
                     '3':{'name':'variable.parameter.annotation.mint'},
                     '4':{'name':'punctuation.section.parens.end.mint'}}},
        {'name':'storage.modifier.annotation.mint','match':r'@[A-Za-z_][A-Za-z0-9_]*'},
        # A member declaration is a whole-line construct in Mint, and these rules
        # must precede the generic keyword rule below or that rule consumes the
        # first word and the shield never engages. Claimed before
        # the embedded Luau grammar so a type annotation on a signal/handler
        # cannot leave a Luau region open across the members that follow.
        declaration(MODIFIERS, 'var'),
        declaration(MODIFIERS, 'func'),
        declaration(None, 'signal'),
        declaration(None, 'on'),
        declaration(MODIFIERS, 'enum'),
        declaration(MODIFIERS, 'struct'),
        declaration(None, 'className|name|extends|tags|pooled|service|package|dynamic|tracked'),
        {'name':'keyword.control.mint','match':pattern(['headers','declarations','body','order'])},
        {'include':'source.luau'}, {'include':'#luau-minimal'}
    ],
    'repository': {
        'comments': {'patterns': [
            {'name':'comment.block.luau','begin':r'--\[\[','end':r'\]\]'},
            {'name':'comment.line.double-dash.luau','match':r'--.*$'}]},
        'strings': {'patterns': [
            {'name':'string.quoted.double.luau','begin':'"','end':'"','patterns':[{'match':r'\\.','name':'constant.character.escape.luau'}]},
            {'name':'string.quoted.single.luau','begin':"'",'end':"'",'patterns':[{'match':r'\\.','name':'constant.character.escape.luau'}]},
            {'name':'string.quoted.other.luau','begin':'`','end':'`','patterns':[{'match':r'\\.','name':'constant.character.escape.luau'}]},
            {'name':'string.quoted.other.long.luau','begin':r'\[\[','end':r'\]\]'}]},
        'luau-minimal': {'patterns': [
            {'name':'keyword.control.luau','match':pattern(['luau'])},
            {'name':'constant.numeric.luau','match':r'\b(?:0[xX][0-9a-fA-F]+|\d+(?:\.\d+)?)\b'},
            {'name':'support.type.luau','match':r'\b(?:number|string|boolean|nil|any|unknown|never)\b'}]}
    }
}
output = root / 'extension/syntaxes/mint.tmLanguage.json'
text = json.dumps(grammar, indent=2, ensure_ascii=False) + '\n'
parser = argparse.ArgumentParser(); parser.add_argument('--check', action='store_true'); args = parser.parse_args()
if args.check:
    if not output.is_file() or output.read_text() != text:
        print(f'{output} is stale; run scripts/gen-extension-grammar.py', file=sys.stderr); sys.exit(1)
else:
    # newline="" keeps LF on Windows; the grammar is compared byte-for-byte.
    output.parent.mkdir(parents=True, exist_ok=True); output.write_text(text, newline="")
