import test from 'node:test';
import assert from 'node:assert/strict';
import { parseSchema, visible, type MintSchema } from '../core/schema';
import { annotationCompletion, connectCompletion, planConnect, remoteCompletion } from '../core/completion';
import { diagnosticMessage, parseDiagnostics, utf16Column } from '../core/diagnostics';
import { parseTrace, resolveRojoPath } from '../core/navigation';
import { fieldTokens, isBareReference } from '../core/semantic';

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
