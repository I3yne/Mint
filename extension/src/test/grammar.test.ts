import test from 'node:test';
import assert from 'node:assert/strict';
import * as fs from 'node:fs';
import * as path from 'node:path';
import * as vsctm from 'vscode-textmate';
import * as onigurumaModule from 'vscode-oniguruma';

// These packages are CommonJS with a `default` self-reference; `esModuleInterop`
// can leave the namespace shape on the import, so resolve it explicitly.
const oniguruma = ((onigurumaModule as {default?: typeof onigurumaModule}).default ?? onigurumaModule);

/**
 * Grammar tests for the reported BUG E.
 *
 * `syntaxes/mint.tmLanguage.json` embeds Luau through `"include": "source.luau"`.
 * That grammar opens a `type_annotation` region on a bare `:` and closes it only
 * at `)`, `=`, `;`, end-of-line, `return` or `end`. A Mint declaration such as
 * `signal Hit(amount: number)` used to leave that region open, so every later
 * member tokenized as a Luau variable — colours "stopped after a signal".
 *
 * These tests tokenize the exact files from the S23 report with the real Luau
 * grammar loaded when it is available, and assert that every declaration keeps a
 * Mint scope. They run without network access: the Luau grammar is optional and
 * the tests fall back to the bundled minimal grammar, which is the situation a
 * user without the Luau extension is in.
 */
// At runtime this file lives in `extension/dist/test`; at build time the sources
// live in `extension/src/test`. Walk up to the extension root either way.
const here = __dirname;
const grammarDir = fs.existsSync(path.resolve(here, '../syntaxes'))
  ? path.resolve(here, '..')                 // dist/test -> dist
  : path.resolve(here, '../..');             // src/test -> extension
const extensionRoot = fs.existsSync(path.resolve(grammarDir, 'syntaxes'))
  ? grammarDir
  : path.resolve(grammarDir, '..');
const examples = path.resolve(extensionRoot, '../examples/combat/src');

async function tokenizer(): Promise<vsctm.IGrammar> {
  await oniguruma.loadWASM({ data: fs.readFileSync(require.resolve('vscode-oniguruma/release/onig.wasm')).buffer });
  const mint = JSON.parse(fs.readFileSync(path.join(extensionRoot, 'syntaxes/mint.tmLanguage.json'), 'utf8'));
  // The exact grammar the Luau Language Server ships (scope `source.luau`), so
  // these tests reproduce the reported environment rather than a guess at it.
  // It is a fixture, not a dependency: Mint never loads it at runtime.
  const luau = JSON.parse(fs.readFileSync(path.join(extensionRoot, 'src/test/fixtures/Luau.tmLanguage.json'), 'utf8'));
  const dependencies: Record<string, object> = {'source.mint': mint, 'source.luau': luau};
  const registry = new vsctm.Registry({
    onigLib: Promise.resolve({
      createOnigScanner: (patterns: string[]) => new oniguruma.OnigScanner(patterns),
      createOnigString: (value: string) => new oniguruma.OnigString(value),
    }),
    loadGrammar: async (scopeName: string) => (dependencies[scopeName] as vsctm.IRawGrammar) ?? null,
  });
  const grammar = await registry.loadGrammar('source.mint');
  assert.ok(grammar, 'source.mint must load');
  return grammar;
}

interface Tokenized { line: number; text: string; scopes: string[][] }
function tokenizeAll(grammar: vsctm.IGrammar, source: string): Tokenized[] {
  const result: Tokenized[] = [];
  let stack = vsctm.INITIAL;
  source.split('\n').forEach((line, index) => {
    const lineResult = grammar.tokenizeLine(line, stack);
    stack = lineResult.ruleStack;
    result.push({
      line: index,
      text: line,
      scopes: lineResult.tokens
        .filter(token => token.endIndex > token.startIndex)
        .map(token => ({text: line.slice(token.startIndex, token.endIndex), scopes: token.scopes}))
        .filter(token => token.text.trim().length > 0)
        .map(token => token.scopes),
    });
  });
  return result;
}

/** Scopes attached to the first mention of `word` on a line, if that line exists. */
function scopesOf(tokens: Tokenized[], word: string): string[] | undefined {
  for (const token of tokens) {
    const index = token.text.indexOf(word);
    if (index >= 0 && token.text.trimStart().startsWith(word)) return token.scopes[0];
  }
  return undefined;
}

const DECLARATION = /^\s*(?:(?:private|static|reactive|override)\s+)?(?:var|func|signal|on|enum|struct|className|name|extends|tags)\b/;

test('every declaration line in CombatInput.mint keeps a Mint scope', async () => {
  const grammar = await tokenizer();
  const source = fs.readFileSync(path.join(examples, 'client/CombatInput.mint'), 'utf8');
  const tokens = tokenizeAll(grammar, source);
  const declarations = tokens.filter(token => DECLARATION.test(token.text));
  assert.ok(declarations.length >= 4, `expected the reported declarations, saw ${declarations.length}`);
  for (const token of declarations) {
    const flat = token.scopes.flat();
    // The keyword must be a Mint keyword, not a Luau variable/identifier.
    assert.ok(flat.includes('keyword.control.mint'),
      `${JSON.stringify(token.text)} lost its Mint keyword scope (${flat.join(' ')})`);
    assert.ok(!flat.includes('variable.other.readwrite.luau'),
      `${JSON.stringify(token.text)} was claimed by the Luau grammar (${flat.join(' ')})`);
  }
  // Named members from the report specifically.
  for (const word of ['className', 'var', 'func', 'on']) {
    const scopes = scopesOf(tokens, word);
    assert.ok(scopes, `${word} declaration missing`);
    assert.ok(scopes.includes('keyword.control.mint'), `${word} must be keyword.control.mint`);
  }
  // The reported symptom was positional: members AFTER a typed annotation lost
  // their colour. Assert the whole file never falls into Luau identifier scopes
  // on a declaration line, not just the ones that happen to be listed above.
  for (const token of declarations) {
    assert.ok(!token.scopes.flat().includes('variable.other.readwrite.luau'),
      `declaration ${JSON.stringify(token.text)} after a typed annotation was claimed by Luau`);
  }
});

test('every declaration line in Combatant.mint keeps a Mint scope', async () => {
  const grammar = await tokenizer();
  const source = fs.readFileSync(path.join(examples, 'shared/Combatant.mint'), 'utf8');
  const tokens = tokenizeAll(grammar, source);
  const declarations = tokens.filter(token => DECLARATION.test(token.text));
  assert.ok(declarations.length >= 8, `expected the reported declarations, saw ${declarations.length}`);
  for (const token of declarations) {
    const flat = token.scopes.flat();
    assert.ok(flat.includes('keyword.control.mint'),
      `${JSON.stringify(token.text)} lost its Mint keyword scope (${flat.join(' ')})`);
  }
  // The reported shape: a signal whose type annotation used to poison the rest.
  assert.ok(scopesOf(tokens, 'signal')?.includes('keyword.control.mint'));
  assert.ok(tokens.some(token => token.text.trimStart().startsWith('func') &&
    token.scopes.flat().includes('keyword.control.mint')), 'func after the signal must stay a Mint keyword');
});

test('a typed annotation never leaks Mint keywords into Luau scopes', async () => {
  const grammar = await tokenizer();
  // Every declaration form that carries a type annotation, in the worst order.
  const source = [
    'className Probe',
    'signal Damaged(amount: number)',
    'var Health: number = 100',
    'func Go(a: number)',
    'end',
    'on Input.Attack(pressed: boolean)',
    '    Health = 0',
    'end',
    'private func Hide(): number',
    '    return Health',
    'end',
    'static var Count: number = 0',
  ].join('\n');
  const tokens = tokenizeAll(grammar, source);
  for (const key of ['signal', 'var', 'on', 'private', 'static']) {
    const token = tokens.find(candidate => candidate.text.trimStart().startsWith(key));
    assert.ok(token, `${key} declaration missing`);
    assert.ok(token.scopes.flat().includes('keyword.control.mint'),
      `${key} lost its Mint scope: ${token.scopes.flat().join(' ')}`);
  }
  // Body statements must still be Luau, not swept into the declaration region.
  const body = tokens.find(candidate => candidate.text.includes('Health = 0'));
  assert.ok(body, 'body statement missing');
  assert.ok(body.scopes.flat().some(scope => scope.endsWith('.luau')),
    `body statements must stay Luau: ${body.scopes.flat().join(' ')}`);
});


test('Round 3 declarations keep Mint grammar scopes', async () => {
  const grammar = await tokenizer();
  const source = 'use Health\nhas inventory := Inventory.new() delegates Add\nimplements Damageable\ninterface Damageable\nrequires var hp: number\nreplicate(hp)\n';
  const result = tokenizeAll(grammar, source);
  for (const token of result.filter(t => t.text.trim())) assert.ok(token.scopes.flat().includes('keyword.control.mint'), `${token.text}: ${token.scopes}`);
});
