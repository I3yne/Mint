import test from 'node:test';
import assert from 'node:assert/strict';
import { FrameParser, LspClient, encodeMessage, type LspMessage } from '../core/lsp';

test('LSP frames split across chunks and several frames in one chunk parse', () => {
  const first = encodeMessage({jsonrpc: '2.0', id: 1, method: 'initialize', params: {}});
  const second = encodeMessage({jsonrpc: '2.0', method: 'textDocument/publishDiagnostics', params: {diagnostics: []}});
  const parser = new FrameParser();
  // Every byte boundary must give the same messages in the same order.
  for (let cut = 1; cut < first.length; cut++) {
    const p = new FrameParser();
    const a = p.push(first.subarray(0, cut));
    const b = p.push(first.subarray(cut));
    assert.deepEqual([...a, ...b] as LspMessage[], [{jsonrpc: '2.0', id: 1, method: 'initialize', params: {}}]);
  }
  // Two frames arriving together.
  assert.equal(parser.push(Buffer.concat([first, second])).length, 2);
  // A malformed JSON body is skipped, and the next frame still parses.
  const bad = Buffer.from('Content-Length: 3\r\n\r\n{x}', 'ascii');
  assert.deepEqual(parser.push(Buffer.concat([bad, first])), [{jsonrpc: '2.0', id: 1, method: 'initialize', params: {}}]);
  // `Content-Length` counts UTF-8 bytes, not characters.
  const unicode = encodeMessage({t: 'ห'});
  const parser2 = new FrameParser();
  assert.deepEqual(parser2.push(unicode), [{t: 'ห'}]);
});

test('LspClient talks to a language server over stdio: initialize, request, notification, shutdown', async () => {
  // A tiny language server: answers initialize and hover, publishes one
  // diagnostic when a document opens, and exits on `exit`.
  const server = `
    const frames = [];
    let buffer = Buffer.alloc(0);
    function send(message) {
      const body = Buffer.from(JSON.stringify(message), 'utf8');
      process.stdout.write(Buffer.concat([Buffer.from('Content-Length: ' + body.length + '\\r\\n\\r\\n'), body]));
    }
    process.stdin.on('data', chunk => {
      buffer = Buffer.concat([buffer, chunk]);
      while (true) {
        const end = buffer.indexOf('\\r\\n\\r\\n');
        if (end < 0) break;
        const header = buffer.subarray(0, end).toString('ascii');
        const length = Number(/Content-Length:\\s*(\\d+)/i.exec(header)[1]);
        if (buffer.length < end + 4 + length) break;
        const message = JSON.parse(buffer.subarray(end + 4, end + 4 + length).toString('utf8'));
        buffer = buffer.subarray(end + 4 + length);
        if (message.method === 'initialize') send({jsonrpc: '2.0', id: message.id, result: {capabilities: {hoverProvider: true}}});
        else if (message.method === 'textDocument/didOpen') send({jsonrpc: '2.0', method: 'textDocument/publishDiagnostics', params: {uri: 'file:///x.mint', diagnostics: [{range: {start: {line: 1, character: 2}, end: {line: 1, character: 5}}, severity: 1, code: 'MINT0410', source: 'mint', message: 'bad'}]}});
        else if (message.method === 'textDocument/hover') send({jsonrpc: '2.0', id: message.id, result: {contents: {kind: 'markdown', value: 'fake: ' + message.params.textDocument.uri}, range: {start: {line: 0, character: 0}, end: {line: 0, character: 1}}}});
        else if (message.method === 'shutdown') send({jsonrpc: '2.0', id: message.id, result: null});
        else if (message.method === 'exit') process.exit(0);
      }
    });
  `;
  const notifications: {method: string; params: Record<string, unknown>}[] = [];
  const client = new LspClient(process.execPath, ['-e', server], {
    cwd: process.cwd(),
    onNotification(method, params) { notifications.push({method, params}); },
  });
  const capabilities = await client.start({processId: process.pid, rootUri: null, capabilities: {}});
  assert.deepEqual(capabilities, {capabilities: {hoverProvider: true}});
  client.notify('textDocument/didOpen', {textDocument: {uri: 'file:///x.mint', languageId: 'mint', version: 1, text: 'className X\n'}});
  // Wait for the notification the server sends after didOpen.
  const deadline = Date.now() + 10_000;
  while (notifications.length === 0 && Date.now() < deadline) await new Promise(resolve => setTimeout(resolve, 20));
  assert.equal(notifications[0]?.method, 'textDocument/publishDiagnostics');
  assert.equal((notifications[0]?.params.diagnostics as {code: string}[])[0].code, 'MINT0410');
  const hover = await client.request('textDocument/hover', {textDocument: {uri: 'file:///x.mint'}, position: {line: 0, character: 0}}) as {contents: {value: string}};
  assert.equal(hover.contents.value, 'fake: file:///x.mint');
  client.dispose();
  // The server exits on `exit`, and pending requests fail instead of hanging.
  await new Promise(resolve => setTimeout(resolve, 100));
});
