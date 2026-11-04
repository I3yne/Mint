import test from 'node:test';
import assert from 'node:assert/strict';
import { parseSchema, visible, type MintSchema } from '../core/schema';
import { connectCompletion } from '../core/completion';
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
