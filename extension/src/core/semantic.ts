import type { MintSchema } from './schema';
export interface FieldToken { line: number; character: number; length: number }
interface Token extends FieldToken { text: string }
/** Lightweight lexer: positions are UTF-16, and comments/strings are never marked. */
function tokens(text: string): Token[] {
  const result: Token[] = [];
  let line = 0, character = 0, i = 0;
  const advance = (count: number): void => {
    for (let n = 0; n < count; n++) { if (text[i++] === '\n') { line++; character = 0; } else character++; }
  };
  while (i < text.length) {
    const c = text[i], next = text[i + 1];
    if (/\s/.test(c)) { advance(1); continue; }
    if (c === '-' && next === '-') {
      advance(2);
      const long = /^\[(=*)\[/.exec(text.slice(i));
      if (long) { const close = `]${long[1]}]`; advance(long[0].length); const end = text.indexOf(close, i); advance(end < 0 ? text.length - i : end - i + close.length); }
      else { while (i < text.length && text[i] !== '\n') advance(1); }
      continue;
    }
    const long = /^\[(=*)\[/.exec(text.slice(i));
    if (long) { const close = `]${long[1]}]`; advance(long[0].length); const end = text.indexOf(close, i); advance(end < 0 ? text.length - i : end - i + close.length); continue; }
    if (c === '"' || c === "'" || c === '`') {
      const quote = c; advance(1);
      while (i < text.length) { if (text[i] === '\\' && i + 1 < text.length) advance(2); else if (text[i] === quote) { advance(1); break; } else advance(1); }
      continue;
    }
    const identifier = /^[A-Za-z_][A-Za-z0-9_]*/.exec(text.slice(i));
    const word = identifier?.[0] ?? c;
    result.push({text: word, line, character, length: word.length});
    advance(word.length);
  }
  return result;
}
/** Conservative lexical shadows suppress bare field highlighting, never explicit self fields. */
export function fieldTokens(text: string, schema: MintSchema): FieldToken[] {
  const stream = tokens(text), fields = new Set(schema.fields.filter(f => !f.static).map(f => f.name));
  const shadows = new Set<string>();
  for (let i = 0; i < stream.length; i++) {
    const token = stream[i];
    if (token.text === 'local' || token.text === 'for') {
      let j = i + 1;
      if (stream[j]?.text === 'function') j++;
      while (j < stream.length && stream[j].line === token.line) {
        if (/^[A-Za-z_]\w*$/.test(stream[j].text)) shadows.add(stream[j].text);
        else if (stream[j].text !== ',') break;
        j++;
      }
    }
    if (token.text === 'func' || token.text === 'function') {
      let j = i + 1;
      while (j < stream.length && stream[j].line === token.line && stream[j].text !== '(') j++;
      if (stream[j]?.text !== '(') continue;
      let depth = 1, expect = true;
      for (j++; j < stream.length && depth > 0; j++) {
        const word = stream[j].text;
        if (word === '(' || word === '{' || word === '[' || word === '<') depth++;
        else if (word === ')' || word === '}' || word === ']' || word === '>') depth--;
        else if (depth === 1 && expect && /^[A-Za-z_]\w*$/.test(word)) { shadows.add(word); expect = false; }
        else if (depth === 1 && word === ',') expect = true;
      }
    }
  }
  return stream.flatMap((token, i) => {
    if (!fields.has(token.text)) return [];
    const previous = stream[i - 1]?.text, before = stream[i - 2]?.text;
    const explicit = previous === '.' && before === 'self';
    if ((previous === '.' || previous === ':') && !explicit) return [];
    if (!explicit && shadows.has(token.text) && previous !== 'var') return [];
    // A name immediately after a class header is a class/tag name, not a field use.
    if (['className', 'name', 'extends', 'tags', 'tracked', 'dynamic'].includes(previous)) return [];
    return [{line: token.line, character: token.character, length: token.length}];
  });
}

/** Check that a definition lookup starts on an identifier token, not text in a comment/string or a member key. */
export function isBareReference(text: string, line: number, character: number): boolean {
  const stream = tokens(text);
  const index = stream.findIndex(token => token.line === line && token.character <= character && character < token.character + token.length);
  if (index < 0 || !/^[A-Za-z_]\w*$/.test(stream[index].text)) return false;
  return stream[index - 1]?.text !== '.' && stream[index - 1]?.text !== ':';
}
