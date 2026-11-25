import test from 'node:test';
import assert from 'node:assert/strict';
import { composedSchema, parseSchema, visible, type MintSchema } from '../core/schema';
import { annotationCompletion, connectCompletion, memberCompletion, planConnect, remoteCompletion, replicaCompletion } from '../core/completion';
import { diagnosticColumns, diagnosticMessage, parseDiagnostics, utf16Column } from '../core/diagnostics';
import { parseTrace, resolveRojoPath } from '../core/navigation';
import { fieldTokens, isBareReference } from '../core/semantic';
import { callableRemotes, facadeVisible, normalisePath, resolveRemoteClass, sameFile } from '../core/remoteClass';

const schema: MintSchema = {schemaVersion: 1, name: 'Hero', file: 'Hero.mint', side: 'shared', className: 'Hero', parent: 'Object',
  fields: [{name:'Health', type:'number', private:false, static:false, reactive:false, line:2}],
  signals: [{name:'Damaged', params:[{name:'amount', type:'number'}, {name:'source', type:'Instance?'}], line:3}], methods:[]};
test('schema version and side visibility', () => {
  assert.equal(parseSchema(JSON.stringify(schema)).signals[0].name, 'Damaged');
  assert.throws(() => parseSchema('{"schemaVersion":2}'));
  assert.equal(visible('client', 'shared'), true); assert.equal(visible('server', 'client'), false);
});
test('schema-driven Connect completion generates blank-line private handler', () => {
  const result = connectCompletion('    Damaged:Con', 15, schema)!;
  assert.equal(result.insertion, 'Connect(function(amount, source)\n\t_onDamaged(amount, source)\nend)');
  assert.equal(result.declaration, '\n\nprivate func _onDamaged(amount: number, source: Instance?)\n\nend\n');
  assert.equal(result.start, 12); assert.equal(result.end, 15);
  assert.equal(connectCompletion('-- Damaged:Con', 14, schema), undefined);
  assert.equal(connectCompletion('Other:Con', 9, schema), undefined);
  assert.equal(connectCompletion('self.Damaged:', 13, {...schema, methods:[{name:'_onDamaged', params:[], line:1}]})?.handler, '_onDamaged2');
  const colliding = {...schema, signals:[{name:'Damaged', params:[{name:'Health', type:'number'}], line:3}]};
  assert.match(connectCompletion('Damaged:', 8, colliding)!.declaration, /_onDamaged\(HealthArg: number\)/);
  assert.match(connectCompletion('Damaged:', 8, colliding)!.insertion, /HealthArg/);
});
test('diagnostics parse and UTF-16 column conversion', () => {
  const [d] = parseDiagnostics('[{"code":"MINT0311","severity":"error","message":"bad","file":"x.mint","line":2,"column":3,"fix":"rename","generated":true}]');
  assert.equal(diagnosticMessage(d), 'bad (generated code)\nFix: rename');
  assert.equal(utf16Column('a😀b', 3), 3);
  assert.throws(() => parseDiagnostics('{"error":"bad"}'));
  assert.throws(() => parseDiagnostics('[{"line":0}]'));
});
test('schema version 2: certainty decides whether a fix or the possible causes are shown', () => {
  const base = '"severity":"error","file":"x.mint","line":2,"column":3,"related":[],"generated":false';
  const [sure, unsure, mislabelled] = parseDiagnostics(`{"schema_version":2,"diagnostics":[
    {"code":"MINT0314","message":"bad super",${base},"certainty":"definite","applicability":"maybe_incorrect","causes":[],"fix":"use a dot"},
    {"code":"MINT0320","message":"unknown name 'heath'",${base},"certainty":"probable","applicability":"none","causes":["the name is misspelled","it has not been declared"]},
    {"code":"MINT0320","message":"m",${base},"certainty":"possible","applicability":"none","causes":["a"],"fix":"do this"}]}`);
  assert.equal(diagnosticMessage(sure), 'bad super\nFix: use a dot');
  assert.equal(diagnosticMessage(unsure), "unknown name 'heath'\nPossible causes (Mint cannot tell which applies):\n  - the name is misspelled\n  - it has not been declared");
  // Negative control: a fix on a diagnostic that is not definite is never shown.
  assert.ok(!diagnosticMessage(mislabelled).includes('do this'));
  assert.deepEqual(parseDiagnostics('{"schema_version":2,"diagnostics":[]}'), []);
  // A newer schema is refused, not half-read; so is a malformed document.
  assert.throws(() => parseDiagnostics('{"schema_version":3,"diagnostics":[]}'), /Update the Mint extension/);
  assert.throws(() => parseDiagnostics('{"schema_version":2}'));
  assert.throws(() => parseDiagnostics(`{"schema_version":2,"diagnostics":[{"code":"X","message":"m",${base},"certainty":"certain"}]}`));
  assert.throws(() => parseDiagnostics(`{"schema_version":2,"diagnostics":[{"code":"X","message":"m",${base},"causes":[1]}]}`));
});
test('a lint shows the setting that decided its level', () => {
  const base = '"file":"x.mint","line":2,"column":3,"related":[],"generated":false,"certainty":"definite","applicability":"maybe_incorrect","causes":[]';
  const [lint] = parseDiagnostics(`{"schema_version":2,"diagnostics":[
    {"code":"MINT1215","severity":"error","message":"chunk is ignored",${base},"fix":"remove it",
     "notes":["lint \`network::class-snapshot-chunk-ignored\` is \`deny\` (\`lint.network\` in mint.config)"],
     "lint":{"name":"class-snapshot-chunk-ignored","category":"network"}}]}`);
  assert.equal(lint.lint?.name, 'class-snapshot-chunk-ignored');
  assert.equal(diagnosticMessage(lint), 'chunk is ignored\nFix: remove it\nNote: lint `network::class-snapshot-chunk-ignored` is `deny` (`lint.network` in mint.config)');
  assert.throws(() => parseDiagnostics(`{"schema_version":2,"diagnostics":[{"code":"X","severity":"error","message":"m",${base},"notes":"text"}]}`));
});
test('a diagnostic marks the range Mint reports, in UTF-16 units, never past the line', () => {
  const line = '    print("h\u00e9llo, \u4e16\u754c \ud83d\ude00", hpp)';
  // `hpp` starts at character column 26 (the emoji is one character, two UTF-16 units).
  assert.deepEqual(diagnosticColumns(line, { column: 26, end_column: 29 }), [26, 29]);
  assert.equal(line.slice(26, 29), 'hpp');
  // Without an end, or with an end that is not after the start: one character.
  assert.deepEqual(diagnosticColumns(line, { column: 26 }), [26, 27]);
  assert.deepEqual(diagnosticColumns(line, { column: 26, end_column: 26 }), [26, 27]);
  assert.deepEqual(diagnosticColumns(line, { column: 26, end_column: 3 }), [26, 27]);
  // One character that is two UTF-16 units is marked whole.
  assert.deepEqual(diagnosticColumns(line, { column: 22 }), [21, 23]);
  // An end past the line is cut at the line; a start past the line marks nothing beyond it.
  assert.deepEqual(diagnosticColumns('abc', { column: 2, end_column: 99 }), [1, 3]);
  assert.deepEqual(diagnosticColumns('abc', { column: 9, end_column: 12 }), [3, 3]);
  assert.deepEqual(diagnosticColumns('', { column: 1 }), [0, 0]);
  assert.throws(() => parseDiagnostics('[{"code":"X","severity":"error","message":"m","file":"x","line":1,"column":1,"end_column":0}]'));
});
test('Roblox and Windows stack trace mapping paths', () => {
  assert.deepEqual(parseTrace("Script 'ReplicatedStorage.Shared.Hero', Line 12"), {path:'ReplicatedStorage.Shared.Hero', line:12, column:1});
  // The exact shape a `[mint net]` handler-error warning carries in Studio: a
  // dotted DataModel path, a line, then ": " and the error text. The trailing
  // text must not become part of the path, or the Rojo lookup fails.
  assert.deepEqual(parseTrace('ServerScriptService.ServerCode.server.Shop:15: boom'),
    {path:'ServerScriptService.ServerCode.server.Shop', line:15, column:1});
  // The same location without the error text, and with a column.
  assert.deepEqual(parseTrace('ServerScriptService.ServerCode.server.Shop:15'),
    {path:'ServerScriptService.ServerCode.server.Shop', line:15, column:1});
  assert.deepEqual(parseTrace('ServerScriptService.ServerCode.server.Shop:15:5'),
    {path:'ServerScriptService.ServerCode.server.Shop', line:15, column:5});
  assert.deepEqual(parseTrace('C:\\project\\out\\Hero.luau:9:4: error'), {path:'C:\\project\\out\\Hero.luau', line:9, column:4});
  const root = {name:'Game', children:[{name:'ReplicatedStorage', children:[{name:'Shared', children:[{name:'Hero',filePaths:['out/shared/Hero.luau']}]}]}]};
  assert.equal(resolveRojoPath(root, 'game.ReplicatedStorage.Shared.Hero'), 'out/shared/Hero.luau');
  assert.equal(resolveRojoPath(root, 'Players.Name.PlayerScripts.Shared.Hero'), 'out/shared/Hero.luau');
  assert.equal(resolveRojoPath(root, 'Shared.Hero'), 'out/shared/Hero.luau');
  const ambiguous = {name:'Game', children:[...root.children, {name:'Other',children:[{name:'Shared',children:[{name:'Hero',filePaths:['out/other/Hero.luau']}]}]}]};
  assert.equal(resolveRojoPath(ambiguous, 'Players.X.Shared.Hero'), undefined);
});
test('semantic field tokens exclude strings, comments, other members and local shadows', () => {
  const text = 'var Health: number = 1\nfunc F(Health: number)\n print(Health, self.Health, other.Health, "Health") -- Health\nend\n';
  assert.deepEqual(fieldTokens(text, schema), [{line:0,character:4,length:6},{line:2,character:20,length:6}]);
});

test('definition lookup ignores comments, strings and member names', () => {
  const text = 'local a = Hero.new() -- Hero\nlocal b = "Hero"\nother.Hero()\n';
  assert.equal(isBareReference(text, 0, 11), true);
  assert.equal(isBareReference(text, 0, 25), false);
  assert.equal(isBareReference(text, 1, 12), false);
  assert.equal(isBareReference(text, 2, 7), false);
});

/** Deterministic shuffle so a failure is reproducible from the seed in its name. */
function shuffle<T>(items: T[], seed: number): T[] {
  const result = [...items];
  let state = seed >>> 0;
  for (let i = result.length - 1; i > 0; i--) {
    state = (state * 1664525 + 1013904223) >>> 0;
    const j = state % (i + 1);
    [result[i], result[j]] = [result[j], result[i]];
  }
  return result;
}

const members: Record<string, {text: string; fields: string[]}> = {
  var: {text: 'var State: number = 1', fields: ['State']},
  varInferred: {text: 'var Elapsed := 0', fields: ['Elapsed']},
  privateVar: {text: 'private var Secret: string = "s"', fields: ['Secret']},
  reactiveVar: {text: 'reactive var Energy: number = 10', fields: ['Energy']},
  staticVar: {text: 'static var Count: number = 0', fields: ['Count']},
  signal: {text: 'signal Damaged(amount: number)', fields: []},
  func: {text: 'func Apply()\n    State += 1\nend', fields: []},
  privateFunc: {text: 'private func Clamp(value: number): number\n    return value\nend', fields: []},
  staticFunc: {text: 'static func Total(): number\n    return 0\nend', fields: []},
  handler: {text: 'on Heartbeat(dt)\n    Elapsed += dt\nend', fields: []},
};
const memberSchema = (fields: string[]): MintSchema => ({schemaVersion: 1, name: 'P', file: 'P.mint', side: 'shared',
  className: 'P', parent: 'Object',
  fields: [...new Set(fields)].map((name, index) => ({name, type: 'number', private: false, static: false, reactive: false, line: index + 2})),
  signals: [{name: 'Damaged', params: [{name: 'amount', type: 'number'}], line: 2}], methods: []});

test('semantic colours survive every member order, signal before or after vars', () => {
  const keys = Object.keys(members);
  // Exhaustive over each pair ordering of the reported shape, plus seeded shuffles
  // of the full member set: member order must be free.
  for (const seed of [1, 7, 42, 1234, 99999, 2026]) {
    const order = shuffle(keys, seed);
    const text = `className P\n${order.map(key => members[key].text).join('\n')}\n`;
    const declared = order.flatMap(key => members[key].fields);
    const fields = declared.filter(flag => !['Secret', 'Count'].includes(flag));
    // Locals shadow nothing here; every non-static field should be coloured.
    const tokens = fieldTokens(text, memberSchema(fields));
    const coloured = tokens.map(token => text.split('\n')[token.line].slice(token.character, token.character + token.length));
    for (const name of fields) assert.ok(coloured.includes(name), `seed ${seed}: ${name} lost its colour in order ${order.join(',')}`);
  }
  // The exact shape from the report: a signal between two vars.
  const reported = 'className P\nvar State: number = 1\nsignal Damaged(amount: number)\nvar Elapsed: number = 0\n';
  const tokens = fieldTokens(reported, memberSchema(['State', 'Elapsed']));
  assert.deepEqual(tokens.map(token => token.line), [1, 3]);
});

test('a half-typed line cannot shadow the rest of the file', () => {
  // An unterminated parameter list used to swallow every following token.
  const text = 'className P\nvar State: number = 1\nfunc Go(\n    State += 1\n';
  const tokens = fieldTokens(text, memberSchema(['State']));
  assert.deepEqual(tokens.map(token => token.line), [1, 3]);
  // Same for an unterminated string.
  const string = 'className P\nvar State: number = 1\nprint("oops\n    State += 1\n';
  assert.deepEqual(fieldTokens(string, memberSchema(['State'])).map(token => token.line), [1, 3]);
});

test('Connect completion works in every position the owner reported', () => {
  const combat = {...memberSchema(['State', 'Elapsed']), signals: [{name: 'Damaged', params: [{name: 'amount', type: 'number'}], line: 3}]};
  const fresh: MintSchema = {...combat, name: 'Fresh', file: 'Fresh.mint', className: 'Fresh'};
  const cases: [string, string, number, MintSchema][] = [
    // (name, line, character, schema)
    ['middle of a func body', '    Damaged:Con', 15, combat],
    ['very bottom of the class', 'Damaged:Con', 11, combat],
    ['directly after an on handler', '    Damaged:Con', 15, combat],
    ['new unsaved file, no other lines', 'Damaged:Con', 11, fresh],
    ['new unsaved file, after a handler', '    Damaged:Con', 15, fresh],
    ['bare colon at the trigger', '    Damaged:', 12, combat],
    ['full Connect typed out', '    Damaged:Connect', 19, combat],
    ['explicit self form', '    self.Damaged:Con', 20, combat],
  ];
  for (const [name, line, character, schema] of cases) {
    const completion = connectCompletion(line, character, schema);
    assert.ok(completion, `${name} produced no completion`);
    assert.equal(completion.handler, '_onDamaged', name);
    assert.equal(completion.start, line.indexOf(':') + 1, name);
    assert.equal(completion.end, character, name);
  }
  // A signal declared with no parameters still completes.
  const bare: MintSchema = {...combat, signals: [{name: 'Ready', params: [], line: 2}]};
  assert.equal(connectCompletion('    Ready:Con', 13, bare)?.insertion, 'Connect(function()\n\t_onReady()\nend)');
});

test('declaration offset lands inside the class body', () => {
  // Mint classes end at end-of-file; the handler must never be appended after
  // the last member's `end` in a way that closes the class.
  const text = 'className P\nsignal Damaged(amount: number)\nfunc Go()\n    print(1)\nend\n';
  const completion = connectCompletion('    Damaged:Con', 15, memberSchema([]))!;
  const combined = text + completion.declaration;
  // The appended member is a sibling of Go, not nested inside it.
  assert.match(combined, /end\n\n\nprivate func _onDamaged\(amount: number\)\n\nend\n$/);
});

/** Split a buffer into lines the way VS Code numbers them (single `\n` lines, `\r` kept). */
const bufferLines = (text: string): string[] => text.split('\n');

test('Connect completion is correct when the cursor is on the very last line', () => {
  const combat: MintSchema = {...memberSchema(['Attacks']),
    name: 'CombatInput', className: 'CombatInput', side: 'client',
    signals: [{name: 'Damaged', params: [{name: 'amount', type: 'number'}], line: 3}],
    methods: [{name: 'Configure', params: [], line: 5}]};
  const buffers: [string, string][] = [
    // (name, buffer that ends with the cursor on `Damaged:Con`)
    ['no trailing newline', 'className CombatInput\nvar Attacks: number = 0\nsignal Damaged(amount: number)\nfunc Configure()\n    Damaged:Con'],
    ['trailing newline', 'className CombatInput\nvar Attacks: number = 0\nsignal Damaged(amount: number)\nfunc Configure()\n    Damaged:Con\nend\n'],
    ['CRLF', 'className CombatInput\r\nvar Attacks: number = 0\r\nsignal Damaged(amount: number)\r\nfunc Configure()\r\n    Damaged:Con'],
    ['inside the last member', 'className CombatInput\nsignal Damaged(amount: number)\nfunc Configure()\n    Damaged:Con\nend\n'],
    ['mid-file control', 'className CombatInput\nsignal Damaged(amount: number)\nfunc Configure()\n    Damaged:Con\nend\nvar Attacks: number = 0\n'],
  ];
  for (const [name, text] of buffers) {
    const lines = bufferLines(text);
    const line = lines.findIndex(candidate => candidate.includes('Damaged:Con'));
    const character = lines[line].length;
    const completion = connectCompletion(lines[line], character, combat)!;
    const plan = planConnect(completion, line, lines.length, lines[lines.length - 1].length);
    // The corruption in F2 came from two edits at the same spot: the append and
    // the replace both addressed the end of the final line, and VS Code applied
    // them in an order that spliced the handler into the callback. Never allow
    // the append to share the cursor's line when the cursor ends the buffer.
    // Fold exactly when the cursor's replacement ends at the end of the buffer:
    // there the append and the replace address the same offset.
    const atDocumentEnd = line === lines.length - 1 && plan.replaceEnd === lines[lines.length - 1].length;
    assert.equal(plan.append === null, atDocumentEnd, `${name}: folding decision`);
    // Whatever the branch, the append must never share the cursor line's text
    // range when both edits are applied to the same document.
    if (plan.append) {
      const sameLine = plan.append.line === line;
      assert.equal(sameLine && plan.append.character === plan.replaceEnd, false,
        `${name}: append collides with the replacement`);
    }
    // Apply exactly one or two disjoint edits, both against the original text.
    const apply = (edits: {line: number; character: number; endLine: number; endCharacter: number; text: string}[]) => {
      const flat = lines.join('\n');
      const offset = (l: number, ch: number) => lines.slice(0, l).reduce((n, s) => n + s.length + 1, 0) + ch;
      let out = flat;
      for (const edit of [...edits].sort((a, b) => offset(b.line, b.character) - offset(a.line, a.character))) {
        out = out.slice(0, offset(edit.line, edit.character)) + edit.text + out.slice(offset(edit.endLine, edit.endCharacter));
      }
      return out;
    };
    const edits = [{line, character: plan.replaceStart, endLine: line, endCharacter: plan.replaceEnd, text: plan.replaceText}];
    if (plan.append) edits.push({...plan.append, endLine: plan.append.line, endCharacter: plan.append.character, text: completion.declaration});
    const result = apply(edits);
    // The callback is formatted at the cursor: one Connect call, correctly nested.
    assert.match(result, /Damaged:Connect\(function\(amount\)\n\t_onDamaged\(amount\)\nend\)/, `${name}: callback`);
    // The handler is the last member, after the class body, with a blank body line.
    assert.match(result, /private func _onDamaged\(amount: number\)\n\nend\n$/, `${name}: declaration last`);
    // Nothing was spliced into or after the callback.
    // The F2 corruption left a tell-tale fragment (`nect(function…`) because the
    // replacement started mid-word; a lone `Connect(` is correct, so anchor on
    // text that can only appear when the edit landed in the wrong place.
    assert.doesNotMatch(result, /\bDama(nect|Connect)|\bCon(nect)?\(function[^\n]*Damaged:Con/, `${name}: no spliced text`);
    // `Damaged:Connect(` contains `Damaged:Con`, so assert the typed text was
    // replaced rather than left dangling: no bare `:Con` remains.
    assert.doesNotMatch(result, /:Con(?![nect])/, `${name}: typed prefix fully replaced`);
    assert.doesNotMatch(result, /private func _onDamaged[\s\S]*Damaged:Connect/, `${name}: declaration before callback`);
    // The result is one well-formed document: exactly one callback and one handler.
    assert.equal(result.split('Damaged:Connect').length - 1, 1, `${name}: single callback`);
    assert.equal(result.split('private func _onDamaged').length - 1, 1, `${name}: single handler`);
  }
});

// --- remote completion (R5) -------------------------------------------------

const remoteSchema: MintSchema = {
  schemaVersion: 1, name: 'Shop', file: 'Shop.mint', side: 'server', className: 'Shop', parent: 'Object',
  fields: [], signals: [],
  methods: [
    { name: 'Buy', line: 6, params: [{ name: 'player', type: 'Player' }, { name: 'itemId', type: 'string' }],
      remote: { qualifiedName: 'Shop.Buy', direction: 'clientToServer', kind: 'event' } },
    { name: 'GetPrice', line: 11, params: [{ name: 'player', type: 'Player' }, { name: 'itemId', type: 'string' }],
      remote: { qualifiedName: 'Shop.GetPrice', direction: 'clientToServer', kind: 'request' } },
    { name: 'Prices', line: 16, params: [] },
  ],
};

test('completion offers only the remotes after ClassName.', () => {
  const plan = remoteCompletion('  Shop.', 7, remoteSchema);
  assert.ok(plan);
  assert.equal(plan.className, 'Shop');
  assert.deepEqual(plan.items.map((item) => item.name), ['Buy', 'GetPrice']);
  // `player` is supplied by the engine, so it is not part of the advertised call.
  assert.match(plan.items[0].detail, /\(itemId: string\)/);
  assert.match(plan.items[0].detail, /client to server/);
});

test('completion filters by the typed prefix and replaces only it', () => {
  const plan = remoteCompletion('  Shop.GetP', 11, remoteSchema);
  assert.ok(plan);
  assert.equal(plan.replaceStart, 7);
  assert.equal(plan.replaceEnd, 11);
  assert.deepEqual(plan.items.map((item) => item.name), ['GetPrice']);
});

test('completion stays out of the way for a local class and plain text', () => {
  // The file's own class uses ordinary member completion.
  assert.equal(remoteCompletion('  Shop.', 7, { ...remoteSchema, className: 'Shop' , methods: [] }), undefined);
  assert.equal(remoteCompletion('local x = 1', 11, remoteSchema), undefined);
});

test('a class with no remotes offers nothing', () => {
  const plain: MintSchema = { ...remoteSchema, className: 'Other', methods: [{ name: 'Ping', line: 3, params: [] }] };
  assert.equal(remoteCompletion('  Shop.', 7, plain), undefined);
});

test('a facade path from a trace resolves through the Rojo sourcemap', () => {
  // A trace inside generated Luau names the facade's instance path; the map
  // command then hands that .luau to `mint map`, which reads the facade's own
  // mintmap (R5). What this pins is that the sourcemap resolves the facade,
  // which is the half the extension owns.
  const tree = { name: 'game', children: [
    { name: 'ReplicatedStorage', children: [
      { name: 'Shared', children: [
        { name: 'ShopRemotes', filePaths: ['out/shared/ShopRemotes.luau'] },
      ] },
    ] },
  ] };
  const file = resolveRojoPath(tree, 'ReplicatedStorage.Shared.ShopRemotes');
  assert.equal(file, 'out/shared/ShopRemotes.luau');
});

test('@remote(...) completes its argument names and the to value', () => {
  // `to` is a closed set of three; a typo is MINT1006, so the editor should not
  // let one happen in the first place.
  const to = annotationCompletion('@remote(to = ', 13);
  assert.deepEqual(to?.items.map((item) => item.name), ['player', 'all', 'except']);
  assert.equal(to?.replaceStart, 13);
  const partial = annotationCompletion('@remote(to = al', 15);
  assert.deepEqual(partial?.items.map((item) => item.name), ['all']);
  // Argument names, filtered by what was typed.
  const args = annotationCompletion('@remote()', 8);
  assert.deepEqual(args?.items.map((item) => item.name), ['to', 'timeout', 'reliable']);
  const timed = annotationCompletion('@remote(ti', 10);
  assert.deepEqual(timed?.items.map((item) => item.name), ['timeout']);
  // Outside an annotation nothing is offered: the provider must not answer for
  // an ordinary call or a plain line.
  assert.equal(annotationCompletion('  print(1)', 10), undefined);
  assert.equal(annotationCompletion('@server', 7), undefined);
});

test('@replicated(...) completes its two class options', () => {
  // The header form takes rate and chunk; a field form takes nothing, so these
  // keys have no other discoverable spelling in the editor.
  const both = annotationCompletion('@replicated()', 12);
  assert.deepEqual(both?.items.map((item) => item.name), ['rate', 'chunk']);
  const partial = annotationCompletion('@replicated(ch', 14);
  assert.deepEqual(partial?.items.map((item) => item.name), ['chunk']);
  assert.equal(partial?.replaceStart, 12);
  // The field spelling is bare: nothing is offered after it.
  assert.equal(annotationCompletion('@replicated ', 12), undefined);
});

// --- BUG K: `Shop.` inside Hud.mint offered Hud's own remotes -----------------
//
// The provider used to pass the current file's schema to `remoteCompletion`
// and never look up the name before the dot. In `Hud.mint` that meant `Shop.`
// offered `Announce`, `AnnounceExcept` and `ShowMessage` — Hud's remotes —
// while the same keystrokes in a file with no remotes offered nothing at all.
// These tests build the real project index, with the Windows path spellings
// the owner saw from `mint schema` (`.\\examples\\shop\\src\\server\\Shop.mint`),
// and assert the resolution rather than only the item list.

const hudSchema: MintSchema = {
  schemaVersion: 1, name: 'Hud', file: '.\\examples\\shop\\src\\client\\Hud.mint',
  side: 'client', className: 'Hud', parent: 'Object', fields: [], signals: [],
  methods: [
    { name: 'ShowMessage', line: 8, params: [{ name: 'text', type: 'string' }],
      remote: { qualifiedName: 'Hud.ShowMessage', direction: 'serverToClient', kind: 'event', target: 'player' } },
    { name: 'Announce', line: 13, params: [{ name: 'text', type: 'string' }],
      remote: { qualifiedName: 'Hud.Announce', direction: 'serverToClient', kind: 'event', target: 'all' } },
    { name: 'AnnounceExcept', line: 18, params: [{ name: 'text', type: 'string' }],
      remote: { qualifiedName: 'Hud.AnnounceExcept', direction: 'serverToClient', kind: 'event', target: 'except' } },
    { name: 'BuySword', line: 22, params: [] },
  ],
};
const shopWindows: MintSchema = {
  ...remoteSchema, file: '.\\examples\\shop\\src\\server\\Shop.mint',
  methods: [
    { name: 'Buy', line: 6, params: [{ name: 'player', type: 'Player' }, { name: 'order', type: 'Purchase' }],
      remote: { qualifiedName: 'Shop.Buy', direction: 'clientToServer', kind: 'event' } },
    { name: 'GetPrice', line: 11, params: [{ name: 'player', type: 'Player' }, { name: 'id', type: 'string' }],
      remote: { qualifiedName: 'Shop.GetPrice', direction: 'clientToServer', kind: 'request' } },
  ],
};

test('BUG K: `Shop.` in Hud.mint resolves Shop from the index, not Hud', () => {
  const index = [
    { fsPath: 'C:\\proj\\examples\\shop\\src\\client\\Hud.mint', schema: hudSchema },
    { fsPath: 'C:\\proj\\examples\\shop\\src\\server\\Shop.mint', schema: shopWindows },
  ];
  const resolved = resolveRemoteClass('Shop', hudSchema, index, 'c:/proj');
  assert.equal(resolved.schema?.className, 'Shop');
  assert.equal(resolved.via, 'index');
  // The item list must be Shop's remotes, not Hud's — this is the bug itself.
  const plan = remoteCompletion('  Shop.', 7, resolved.schema!, hudSchema.side)!;
  assert.deepEqual(plan.items.map((item) => item.name), ['Buy', 'GetPrice']);
  assert.ok(!plan.items.some((item) => item.name === 'Announce'), 'must not offer Hud remotes');
  // And with the old behaviour the answer would have been Hud's own list, which
  // is exactly what the owner saw; asserting it here keeps the regression
  // legible if the provider ever passes the wrong schema again.
  const wrong = remoteCompletion('  Shop.', 7, hudSchema)!;
  assert.deepEqual(wrong.items.map((item) => item.name), ['ShowMessage', 'Announce', 'AnnounceExcept']);
});

test('BUG K: Windows path spellings still match the indexed file', () => {
  // `mint schema` reports `.\examples\...` with backslashes; the index holds a
  // URI fsPath with forward slashes and a capital drive letter. Comparing those
  // as strings never matched, which is why the fix has to normalise rather than
  // concatenate.
  const root = 'C:\\proj';
  assert.equal(normalisePath('.\\examples\\shop\\src\\server\\Shop.mint', root), 'c:/proj/examples/shop/src/server/shop.mint');
  assert.equal(normalisePath('C:/proj/examples/shop/src/server/Shop.mint'), 'c:/proj/examples/shop/src/server/shop.mint');
  assert.ok(sameFile('c:\\proj\\examples\\shop\\src\\server\\Shop.mint', 'C:/PROJ/examples/shop/src/server/Shop.mint'));
  // A schema reporting a project-relative path must still be placed correctly.
  const index = [{ fsPath: 'C:\\proj\\examples\\shop\\src\\server\\Shop.mint', schema: shopWindows }];
  const resolved = resolveRemoteClass('Shop', hudSchema, index, 'c:/proj');
  assert.equal(resolved.schema?.className, 'Shop');
});

test('BUG K: the file being closed does not matter, the index is on disk', () => {
  // `Shop.mint` is not an open document in the owner's editor; the indexer walks
  // `.mint` files on disk, so nothing here depends on editor state. The test
  // states it so a future change to index open documents only fails loudly.
  const index = [{ fsPath: '/proj/examples/shop/src/server/Shop.mint', schema: shopWindows }];
  assert.ok(resolveRemoteClass('Shop', hudSchema, index, '/proj').schema);
});

test('facade direction: a client file is offered client-to-server remotes only', () => {
  // Reaching `Shop.*` from a client file means the facade stub runs
  // `Net.fireServer`, so only client-to-server remotes are invocable. Showing a
  // server-to-client one would be code the analyzer rejects.
  const mixed: MintSchema = {
    ...shopWindows,
    methods: [
      ...shopWindows.methods,
      { name: 'Ping', line: 20, params: [], remote: { qualifiedName: 'Shop.Ping', direction: 'serverToClient', kind: 'event', target: 'all' } },
    ],
  };
  assert.deepEqual(callableRemotes(mixed, 'client').map((method) => method.name), ['Buy', 'GetPrice']);
  // A server file reaching the same class gets the opposite set, which is the
  // real check that the filter follows the caller rather than the class.
  assert.deepEqual(callableRemotes(mixed, 'server').map((method) => method.name), ['Ping']);
  // A shared module has no facade to call through, so it sees them all.
  assert.deepEqual(callableRemotes(mixed, 'shared').map((method) => method.name), ['Buy', 'GetPrice', 'Ping']);
});

test('facade visibility differs from inheritance visibility', () => {
  // `visible` answers "may I inherit from it", where a client never sees a
  // server class. A facade is the opposite exception, so reusing `visible` here
  // would hide every class a client is supposed to call.
  assert.equal(visible('client', 'server'), false);
  assert.equal(facadeVisible('client', 'server'), true);
  assert.equal(facadeVisible('server', 'client'), true);
  assert.equal(facadeVisible('client', 'shared'), true);
  assert.equal(facadeVisible('server', 'shared'), true);
  // Same side is not reachable through a facade: those files use the class.
  assert.equal(facadeVisible('client', 'client'), false);
  assert.equal(facadeVisible('server', 'server'), false);
  assert.equal(facadeVisible('shared', 'shared'), false);
});

test('BUG K: an unknown class names what the project does know', () => {
  const index = [{ fsPath: 'C:\\proj\\Shop.mint', schema: shopWindows }];
  const resolved = resolveRemoteClass('Shpo', hudSchema, index, 'C:\\proj');
  assert.equal(resolved.schema, undefined);
  assert.equal(resolved.via, 'none');
  // A typo must be recognisable from the log line alone.
  assert.deepEqual(resolved.known, ['Shop']);
});

test('a same-side class is not offered as a facade', () => {
  // Two client classes cannot call each other's remotes through a facade.
  const other: MintSchema = { ...hudSchema, className: 'Menu', file: 'Menu.mint' };
  const resolved = resolveRemoteClass('Menu', hudSchema, [{ fsPath: '/p/Menu.mint', schema: other }], '/p');
  assert.equal(resolved.schema, undefined);
});

test('an underscore-prefixed local still resolves, and says so', () => {
  // `local _Shop = require(...)` is the Luau idiom for a deliberately unused
  // binding; refusing the name would make the completion depend on a style
  // choice rather than on what the name refers to.
  const index = [{ fsPath: '/p/Shop.mint', schema: shopWindows }];
  const resolved = resolveRemoteClass('_Shop', hudSchema, index, '/p');
  assert.equal(resolved.schema?.className, 'Shop');
  assert.equal(resolved.via, 'underscore');
  // The replacement range must still cover what the user typed, not the bare name.
  assert.equal(resolved.className, '_Shop');
});

test('a class and its own file agree, so ordinary completion is untouched', () => {
  // `Shop.` inside Shop.mint is a same-side class reference: its remotes are not
  // facade members there, so the provider declines rather than offering them.
  const resolved = resolveRemoteClass('Shop', shopWindows, [{ fsPath: '/p/Shop.mint', schema: shopWindows }], '/p');
  assert.equal(resolved.via, 'current');
  assert.equal(resolved.schema?.className, 'Shop');
});

test('a stale duplicate class in another project does not shadow the real one', () => {
  // Two workspace folders can each hold a `Shop`. The file's own project wins,
  // and among equals the one that actually declares remotes wins, so a copy
  // left over from another project cannot answer with an empty list.
  const stale: MintSchema = { ...shopWindows, methods: [] };
  const index = [
    { fsPath: 'C:\\other\\Shop.mint', schema: stale },
    { fsPath: 'C:\\proj\\examples\\shop\\src\\server\\Shop.mint', schema: shopWindows },
  ];
  const resolved = resolveRemoteClass('Shop', hudSchema, index, 'C:\\proj');
  assert.deepEqual(resolved.schema?.methods.map((method) => method.name), ['Buy', 'GetPrice']);
  // With no usable project root, the one with remotes still wins.
  const noRoot = resolveRemoteClass('Shop', hudSchema, index);
  assert.deepEqual(noRoot.schema?.methods.map((method) => method.name), ['Buy', 'GetPrice']);
});

test('the class name in the file is answered as current even with no remotes', () => {
  // Falling through to the index here would report "no class" for a name that is
  // right in front of the user; `current` explains it instead.
  const plain: MintSchema = { ...hudSchema, methods: [] };
  const resolved = resolveRemoteClass('Hud', plain, [{ fsPath: '/p/Hud.mint', schema: plain }], '/p');
  assert.equal(resolved.via, 'current');
  assert.equal(resolved.schema?.className, 'Hud');
});

test('BUG K end to end: the provider flow with real `mint schema` JSON', () => {
  // The shapes here are what `mint schema` actually prints (`--stdin` from a
  // buffer or from disk), including fields the provider does not read, so the
  // parser and the resolver are exercised together rather than on a hand-made
  // object that could omit whatever the code happens to need.
  const shopJson = JSON.stringify({
    schemaVersion: 1, name: 'Shop', file: '.\\examples\\shop\\src\\server\\Shop.mint', side: 'server',
    explicitSide: true, parent: 'Object', className: 'Shop', tags: [], dynamicTags: false, trackedTags: [],
    annotations: [], annotationArgs: {}, fields: [], signals: [], ons: [], usesMaid: false,
    methods: [
      { name: 'Buy', params: [{ name: 'player', type: 'Player' }, { name: 'order', type: 'Purchase' }], line: 15,
        annotations: ['remote'], annotationsArgs: {}, remote: { qualifiedName: 'Shop.Buy', direction: 'clientToServer', kind: 'event' } },
      { name: 'GetPrice', params: [{ name: 'player', type: 'Player' }, { name: 'id', type: 'string' }], line: 24,
        annotations: ['remote'], annotationsArgs: {}, remote: { qualifiedName: 'Shop.GetPrice', direction: 'clientToServer', kind: 'request' } },
    ],
  });
  const hudJson = JSON.stringify({
    schemaVersion: 1, name: 'Hud', file: '.\\examples\\shop\\src\\client\\Hud.mint', side: 'client',
    explicitSide: true, parent: 'Object', className: 'Hud', tags: [], dynamicTags: false, trackedTags: [],
    annotations: [], annotationArgs: {}, fields: [], signals: [], ons: [], usesMaid: false,
    methods: [
      { name: 'Announce', params: [{ name: 'text', type: 'string' }], line: 13, annotations: ['remote'], annotationsArgs: {},
        remote: { qualifiedName: 'Hud.Announce', direction: 'serverToClient', kind: 'event', target: 'all' } },
    ],
  });
  const hudDoc = parseSchema(hudJson);
  const index = [
    { fsPath: 'C:\\Users\\dev\\proj\\examples\\shop\\src\\client\\Hud.mint', schema: hudDoc },
    { fsPath: 'C:\\Users\\dev\\proj\\examples\\shop\\src\\server\\Shop.mint', schema: parseSchema(shopJson) },
  ];
  const root = 'C:\\Users\\dev\\proj';
  const resolved = resolveRemoteClass('Shop', hudDoc, index, root);
  assert.equal(resolved.schema?.className, 'Shop');
  const plan = remoteCompletion('    Shop.', 9, resolved.schema!, hudDoc.side)!;
  assert.deepEqual(plan.items.map((item) => item.name), ['Buy', 'GetPrice']);
  // The two path spellings still have to be recognised as the same file, or the
  // ranking picks the wrong entry once more than one project is open.
  assert.ok(sameFile(index[1].fsPath, '.\\examples\\shop\\src\\server\\Shop.mint', root));
});

test('`Enemy.` on the client offers the replica API, and on the server nothing', () => {
  // Shape taken from the real thing: `mint schema src/server/Enemy.mint` on the
  // R2 fixture prints `annotations: []` on the header with no replication class
  // key (it indexes one file and never builds the IR), and marks each field with
  // `annotations: ["replicated"]`. Keying off the key instead of the annotations
  // would silently offer nothing.
  const enemy = parseSchema(JSON.stringify({
    schemaVersion: 1, name: 'Enemy', file: 'src/server/Enemy.mint', side: 'server',
    explicitSide: true, parent: 'Object', className: 'Enemy', tags: [], dynamicTags: false,
    trackedTags: [], annotations: [], annotationArgs: {}, signals: [], ons: [], usesMaid: false,
    fields: [
      { name: 'hp', type: 'number', private: false, static: false, reactive: false, line: 5, annotations: ['replicated'] },
      { name: 'loot', type: '{string}', private: false, static: false, reactive: false, line: 6, annotations: ['replicated'] },
      { name: 'scratch', type: 'number', private: false, static: false, reactive: false, line: 7, annotations: [] },
    ],
    methods: [],
  }));
  const plan = replicaCompletion('    Enemy.', 10, enemy, 'client')!;
  const names = plan.items.map((item) => item.name);
  // The facade's six fixed members first, then the replicated fields.
  assert.deepEqual(names, ['getAll', 'getById', 'count', 'onEach', 'Added', 'Removed', 'hp', 'loot']);
  // `scratch` is not replicated, so it is not on a replica.
  assert.ok(!names.includes('scratch'));
  assert.equal(plan.className, 'Enemy');
  assert.equal(plan.replaceStart, 10);
  // Typing prunes, and the replacement range covers exactly what was typed.
  const partial = replicaCompletion('    Enemy.getB', 14, enemy, 'client')!;
  assert.deepEqual(partial.items.map((item) => item.name), ['getById']);
  assert.equal(partial.replaceStart, 10);
  // The replica API is client-only: on a server file `Enemy` is the class.
  assert.equal(replicaCompletion('    Enemy.', 10, enemy, 'server'), undefined);
  // A client class is not a replicated class.
  const hud = parseSchema(JSON.stringify({
    ...JSON.parse(JSON.stringify(enemy)), name: 'Hud', side: 'client', className: 'Hud',
    fields: [], methods: [],
  }));
  assert.equal(replicaCompletion('    Hud.', 8, hud, 'client'), undefined);
});

test('`Enemy.` resolves through the index for a class with no remotes at all', () => {
  // The replica API must not depend on the class declaring a remote: a class
  // that only replicates is the normal case in the R2 examples, and the index
  // ranking used to prefer a class "that has remotes", which a replicated-only
  // class never does. Nothing here should need a remote to be found.
  const enemy = parseSchema(JSON.stringify({
    schemaVersion: 1, name: 'Enemy', file: 'examples\\combat\\src\\server\\Enemy.mint', side: 'server',
    explicitSide: true, parent: 'Object', className: 'Enemy', tags: [], dynamicTags: false,
    trackedTags: [], annotations: [], annotationArgs: {}, signals: [], ons: [], usesMaid: false,
    fields: [
      { name: 'hp', type: 'number', private: false, static: false, reactive: false, line: 5, annotations: ['replicated'] },
    ],
    methods: [],
  }));
  const view = parseSchema(JSON.stringify({
    schemaVersion: 1, name: 'EnemyView', file: 'examples\\combat\\src\\client\\EnemyView.mint', side: 'client',
    explicitSide: true, parent: 'Object', className: 'EnemyView', tags: [], dynamicTags: false,
    trackedTags: [], annotations: [], annotationArgs: {}, signals: [], ons: [], usesMaid: false,
    fields: [], methods: [],
  }));
  const index = [{fsPath: 'examples\\combat\\src\\server\\Enemy.mint', schema: enemy}];
  const resolved = resolveRemoteClass('Enemy', view, index, 'examples\\combat');
  assert.equal(resolved.schema?.className, 'Enemy');
  const plan = replicaCompletion('Enemy.', 6, resolved.schema!, view.side)!;
  assert.ok(plan.items.map((item) => item.name).includes('onEach'));
});

test('every spelling `mint schema` has produced normalises to one path', () => {
  // Measured, not invented: the owner's Windows output is `.\\examples\\…`, this
  // project's Linux output is `examples/…`, and an editor URI is `C:/…`. All
  // three name the same file and must land on the same string.
  const root = 'C:\\Users\\I3yne\\Mint-Extension';
  const expected = 'c:/users/i3yne/mint-extension/examples/shop/src/server/shop.mint';
  const spellings = [
    '.\\examples\\shop\\src\\server\\Shop.mint',
    'examples/shop/src/server/Shop.mint',
    './/examples/shop/src/server/Shop.mint',
    'C:\\Users\\I3yne\\Mint-Extension\\examples\\shop\\src\\server\\Shop.mint',
    'c:/users/i3yne/mint-extension/examples/shop/src/server/Shop.mint',
  ];
  for (const spelling of spellings) assert.equal(normalisePath(spelling, root), expected, spelling);
  // A different file must not collide, or the index would pick the wrong class.
  assert.notEqual(normalisePath('.\\examples\\shop\\src\\client\\Hud.mint', root), expected);
});

test('a drive-letter path with a colon parses as file, line and column', () => {
  // The colon in `C:` is a separator candidate for any naive `split(':')`, so the
  // drive letter, the line and the column are three colons in one line. VS Code
  // opened a file literally named `C` before this was pinned down.
  assert.deepEqual(
    parseTrace('C:\\Users\\w\\proj\\src\\Enemy.mint:26:5'),
    { path: 'C:\\Users\\w\\proj\\src\\Enemy.mint', line: 26, column: 5 },
  );
  // Line only, no column: the column defaults to 1 and must not eat the drive.
  assert.deepEqual(
    parseTrace('C:\\Users\\w\\proj\\src\\Enemy.mint:26'),
    { path: 'C:\\Users\\w\\proj\\src\\Enemy.mint', line: 26, column: 1 },
  );
  // The gnu-format line `mint check` prints, with trailing error text.
  assert.deepEqual(
    parseTrace('C:\\Users\\w\\proj\\src\\Enemy.mint:26:5: error: bad'),
    { path: 'C:\\Users\\w\\proj\\src\\Enemy.mint', line: 26, column: 5 },
  );
  // A bare UNC path with a colon-free file name still splits on its coordinates.
  assert.deepEqual(
    parseTrace('\\\\server\\share\\src\\Enemy.mint:7:2'),
    { path: '\\\\server\\share\\src\\Enemy.mint', line: 7, column: 2 },
  );
  // A path with no coordinates at all is not a location.
  assert.equal(parseTrace('C:\\Users\\w\\proj\\src\\Enemy.mint'), undefined);
});

test('a verbatim path normalises to the same file as its plain spelling', () => {
  // `fs.realpathSync` returns `\\?\C:\...` on Windows. Treating that as a UNC
  // path made it normalise to `//?/c:/...`, which matched no other spelling of
  // the same file -- so a diagnostic's path never equalled a workspace path.
  assert.equal(normalisePath('\\\\?\\C:\\proj\\src\\Enemy.mint'), 'c:/proj/src/enemy.mint');
  assert.equal(normalisePath('\\\\?\\C:\\proj\\src\\Enemy.mint'), normalisePath('C:\\proj\\src\\Enemy.mint'));
  // The verbatim spelling of a UNC path is `\\?\UNC\srv\share\x`, not `\\?\srv...`.
  assert.equal(normalisePath('\\\\?\\UNC\\srv\\share\\x.mint'), normalisePath('\\\\srv\\share\\x.mint'));
  assert.equal(normalisePath('\\\\?\\UNC\\srv\\share\\x.mint'), '//srv/share/x.mint');
  // Mixed separators in the same string, which is what a `join("src/X")` produces.
  assert.equal(normalisePath('C:\\proj\\src/Enemy.mint'), normalisePath('C:/proj/src/Enemy.mint'));
});

test('the file a diagnostic names is the file the workspace has open', () => {
  // The whole point of the two fixes above: a diagnostic whose path came from a
  // canonicalised Windows path must compare equal to the editor's fsPath.
  const diagnosticPath = '\\\\?\\C:\\Users\\w\\proj\\examples\\combat\\src\\server\\Enemy.mint';
  const editorPath = 'C:/Users/w/proj/examples/combat/src/server/Enemy.mint';
  assert.ok(sameFile(diagnosticPath, editorPath));
  assert.equal(normalisePath(diagnosticPath), normalisePath(editorPath));
});


test('component members, nested dependencies and interface parameters feed completion and semantic colours', () => {
  const contract: MintSchema = {...schema, name:'Damageable', className:'Damageable', file:'Damageable.mint', fileKind:'interface', fields:[], signals:[], methods:[{name:'Hit', params:[], line:2}]};
  const inner: MintSchema = {...schema, name:'Health', className:'Health', file:'Health.mint', parent:'Component', fields:[{name:'stamina', type:'number', private:false, static:false, reactive:false, line:2}, {name:'secret', type:'number', private:true, static:false, reactive:false, line:3}], signals:[], methods:[{name:'Damage', params:[], line:4, kind:'public'}]};
  const outer: MintSchema = {...schema, name:'Outer', className:'Outer', file:'Outer.mint', parent:'Component', fields:[], signals:[], methods:[], components:[{target:'Health', isPath:false}]};
  const host: MintSchema = {...schema, components:[{target:'Outer', isPath:false}], methods:[]};
  const composed = composedSchema(host, [host, inner, outer, contract]);
  assert.deepEqual(composed.fields.map(f => f.name), ['stamina', 'Health']);
  assert.ok(composed.methods.some(m => m.name === 'Damage'));
  assert.ok(!composed.fields.some(f => f.name === 'secret'));
  assert.deepEqual(fieldTokens('func Tick()\n self.stamina += 1\nend\n', composed), [{line:1,character:6,length:7}]);
  assert.ok(memberCompletion('self.Da', 7, composed, [], 'func Tick()\nself.Da')?.items.some(item => item.name === 'Damage'));
  const plan = memberCompletion('target:Hi', 9, composed, [contract], 'func Tick(target: Damageable)\n target:Hi');
  assert.deepEqual(plan?.items.map(item => item.name), ['Hit']);
  assert.equal(memberCompletion('target:Hi', 9, composed, [contract], 'func Tick(target: Damageable)\n local target = {}\n target:Hi'), undefined);
  assert.equal(memberCompletion('missing:Hi', 10, composed, [contract], 'func Tick(target: Damageable)\n missing:Hi'), undefined);
  const pathHost = {...host, file:'/project/src/Host.mint', components:[{target:'components/Health', isPath:true}]};
  const wrong = {...inner, file:'/project/other/Health.mint', fields:[{...inner.fields[0], name:'wrong'}]};
  const right = {...inner, file:'/project/src/components/Health.mint'};
  const byPath = composedSchema(pathHost, [wrong, right]);
  assert.ok(byPath.fields.some(field => field.name === 'stamina'));
  assert.ok(!byPath.fields.some(field => field.name === 'wrong'));
  outer.components = [{target:'Outer', isPath:false}];
  assert.doesNotThrow(() => composedSchema(host, [host, outer]));
});

test('component module Roblox traces resolve through Rojo', () => {
  const root = {name:'Game', children:[{name:'ServerScriptService',children:[{name:'ServerCode',children:[{name:'Health',filePaths:['out/server/Health.luau']}]}]}]};
  assert.equal(resolveRojoPath(root, 'game.ServerScriptService.ServerCode.Health'), 'out/server/Health.luau');
});
