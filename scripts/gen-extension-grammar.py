#!/usr/bin/env python3
"""Generate Mint TextMate keywords from the compiler's canonical keyword data."""
import argparse, json, pathlib, re, sys
root = pathlib.Path(__file__).resolve().parents[1]
data = json.loads((root / 'data/keywords.json').read_text())
def pattern(keys):
    words = sorted({word for key in keys for word in data[key]}, key=lambda s: (-len(s), s))
    return r'\b(?:' + '|'.join(map(re.escape, words)) + r')\b'
grammar = {
    'name': 'Mint', 'scopeName': 'source.mint',
    'patterns': [
        {'include': '#comments'}, {'include': '#strings'},
        {'name':'storage.modifier.annotation.mint','match':r'@[A-Za-z_][A-Za-z0-9_]*'},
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
    output.parent.mkdir(parents=True, exist_ok=True); output.write_text(text)
