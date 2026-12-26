import * as vscode from 'vscode';
import * as fs from 'node:fs/promises';
import * as path from 'node:path';
import { execFile } from 'node:child_process';
import { annotationCompletion, connectCompletion, memberCompletion, parseRemoteIdentifier, planConnect, remoteCompletion, replicaCompletion } from './core/completion';
import { resolveRemoteClass } from './core/remoteClass';
import { diagnosticColumns, diagnosticMessage, parseDiagnostics, utf16Column, type MintDiagnostic } from './core/diagnostics';
import { outputPath, parseTrace, resolveRojoPath, type RojoNode } from './core/navigation';
import { fieldTokens, isBareReference } from './core/semantic';
import { composedSchema, parseSchema, visible, type MintSchema } from './core/schema';
import { LspClient } from './core/lsp';

interface Result { stdout: string; stderr: string; code: number }
/** `input` is written to stdin; it lets the CLI analyze an unsaved buffer. */
function execute(command: string, args: string[], cwd: string, timeout = 120_000, input?: string): Promise<Result> {
  return new Promise((resolve, reject) => {
    const child = execFile(command, args, { cwd, timeout, maxBuffer: 16 * 1024 * 1024, windowsHide: true }, (error, stdout, stderr) => {
      if (error && typeof error.code !== 'number') { reject(error); return; }
      resolve({ stdout, stderr, code: error && typeof error.code === 'number' ? error.code : 0 });
    });
    if (input !== undefined) child.stdin?.end(input);
  });
}
function setting(name: string, uri?: vscode.Uri): string {
  return vscode.workspace.getConfiguration('mint', uri).get<string>(name) ?? (name === 'rojoPath' ? 'rojo' : 'mint');
}
async function projectRoot(uri?: vscode.Uri): Promise<string | undefined> {
  if (uri?.scheme === 'file') {
    let current = path.dirname(uri.fsPath);
    const workspace = vscode.workspace.getWorkspaceFolder(uri)?.uri.fsPath;
    while (true) {
      try { if ((await fs.stat(path.join(current, 'mint.config'))).isFile()) return current; } catch { /* keep looking */ }
      if (current === workspace || current === path.dirname(current)) break;
      current = path.dirname(current);
    }
  }
  for (const workspace of vscode.workspace.workspaceFolders ?? []) {
    try { if ((await fs.stat(path.join(workspace.uri.fsPath, 'mint.config'))).isFile()) return workspace.uri.fsPath; } catch { /* try next workspace */ }
  }
  return undefined;
}
function activeUri(): vscode.Uri | undefined { return vscode.window.activeTextEditor?.document.uri; }

class SchemaStore {
  private cache = new Map<string, {key: string; schema: MintSchema}>();
  private indexes = new Map<string, {expires: number; values: {uri: vscode.Uri; schema: MintSchema}[]}>();
  clear(): void { this.cache.clear(); this.indexes.clear(); }
  /**
   * Ask the compiler for the member index of one file.
   *
   * A buffer that is open in the editor is sent over stdin and parsed
   * tolerantly, because it is usually mid-sentence: the very line that needs a
   * completion is the line the strict parser would reject. Saved files on disk
   * keep using the strict path, so this never invents a member for code that
   * does not compile.
   */
  async schema(uri: vscode.Uri): Promise<MintSchema | undefined> {
    if (uri.scheme !== 'file') return undefined;
    try {
      const open = vscode.workspace.textDocuments.find(document => document.uri.toString() === uri.toString() && !document.isClosed);
      const key = open ? `buffer:${open.version}` : await fs.stat(uri.fsPath).then(stat => `disk:${stat.mtimeMs}:${stat.size}`);
      const previous = this.cache.get(uri.fsPath);
      if (previous && previous.key === key) return previous.schema;
      const root = await projectRoot(uri) ?? path.dirname(uri.fsPath);
      const args = ['schema', uri.fsPath];
      const result = open
        ? await execute(setting('executablePath', uri), [...args, '--stdin', '--tolerant'], root, 15_000, open.getText())
        : await execute(setting('executablePath', uri), args, root, 15_000);
      if (result.code !== 0) return undefined;
      const schema = parseSchema(result.stdout);
      this.cache.set(uri.fsPath, {key, schema});
      return schema;
    } catch { return undefined; }
  }
  async index(root: string): Promise<{uri: vscode.Uri; schema: MintSchema}[]> {
    const cached = this.indexes.get(root);
    if (cached && cached.expires > Date.now()) return cached.values;
    const files = await vscode.workspace.findFiles(new vscode.RelativePattern(root, '**/*.mint'), '**/{out,node_modules,.mint,.git}/**');
    const values: {uri: vscode.Uri; schema: MintSchema}[] = [];
    // Limit concurrent CLI processes on large projects.
    for (let i = 0; i < files.length; i += 4) {
      const batch = await Promise.all(files.slice(i, i + 4).map(async uri => ({uri, schema: await this.schema(uri)})));
      for (const item of batch) if (item.schema) values.push({uri: item.uri, schema: item.schema});
    }
    this.indexes.set(root, {expires: Date.now() + 3000, values});
    return values;
  }
  /**
   * The project index with each schema's absolute path attached.
   *
   * The completion provider needs to match a *typed name* to a file that is
   * usually not open, and to prefer the one in the same project. `index()`
   * already walks every `.mint` on disk and asks the compiler for its schema;
   * this only keeps the path alongside, which the cache holds anyway.
   */
  async indexed(root: string): Promise<{ fsPath: string; schema: MintSchema }[]> {
    return (await this.index(root)).map(entry => ({fsPath: entry.uri.fsPath, schema: entry.schema}));
  }
  async withParent(uri: vscode.Uri): Promise<MintSchema | undefined> {
    const schema = await this.schema(uri);
    if (!schema) return schema;
    const root = await projectRoot(uri);
    if (!root) return schema;
    const candidates = await this.index(root);
    return composedSchema(schema, candidates.map(candidate => candidate.schema));
  }
}

export function activate(context: vscode.ExtensionContext): void {
  const schemas = new SchemaStore();
  const diagnostics = vscode.languages.createDiagnosticCollection('mint');
  const output = vscode.window.createOutputChannel('Mint');
  const projectDiagnostics = new Map<string, vscode.Uri[]>();
  const checks = new Map<string, number>();
  const timers = new Map<string, NodeJS.Timeout>();
  const lspDiagnostics = vscode.languages.createDiagnosticCollection('mint-lsp');
  const lspOpen = new Map<string, number>();
  let lspClient: LspClient | undefined;
  let lspStarting: Promise<LspClient | undefined> | undefined;
  context.subscriptions.push(diagnostics, output, lspDiagnostics, {dispose: () => {
    for (const timer of timers.values()) clearTimeout(timer);
    lspClient?.dispose();
  }});

  function lspEnabled(uri?: vscode.Uri): boolean {
    return vscode.workspace.getConfiguration('mint', uri).get<boolean>('useLanguageServer', true);
  }
  function lspRange(range: unknown): vscode.Range {
    const value = (range ?? {}) as {start?: {line?: number; character?: number}; end?: {line?: number; character?: number}};
    const start = value.start ?? {};
    const end = value.end ?? start;
    return new vscode.Range(Math.max(0, Number(start.line) || 0), Math.max(0, Number(start.character) || 0),
      Math.max(0, Number(end.line) || 0), Math.max(0, Number(end.character) || 0));
  }
  function publishLspDiagnostics(params: Record<string, unknown>): void {
    const uriText = typeof params.uri === 'string' ? params.uri : '';
    if (!uriText) return;
    const entries = Array.isArray(params.diagnostics) ? params.diagnostics : [];
    const values = entries.map((raw) => {
      const entry = raw as Record<string, unknown>;
      const severity = entry.severity === 2 ? vscode.DiagnosticSeverity.Warning
        : entry.severity === 3 ? vscode.DiagnosticSeverity.Information
        : entry.severity === 4 ? vscode.DiagnosticSeverity.Hint : vscode.DiagnosticSeverity.Error;
      const diagnostic = new vscode.Diagnostic(lspRange(entry.range), String(entry.message ?? ''), severity);
      const code = entry.code;
      if (code !== undefined && code !== null) diagnostic.code = typeof code === 'object' && code !== null && 'value' in code ? (code as {value?: string | number}).value : code as string | number;
      diagnostic.source = typeof entry.source === 'string' ? entry.source : 'Mint';
      return diagnostic;
    });
    lspDiagnostics.set(vscode.Uri.parse(uriText), values);
  }
  function lspSendOpen(client: LspClient, document: vscode.TextDocument): void {
    if (document.languageId !== 'mint' || document.uri.scheme !== 'file') return;
    const key = document.uri.toString();
    if (lspOpen.has(key)) return;
    lspOpen.set(key, document.version);
    client.notify('textDocument/didOpen', {textDocument: {uri: key, languageId: 'mint', version: document.version, text: document.getText()}});
  }
  function lspSendChange(client: LspClient, document: vscode.TextDocument): void {
    const key = document.uri.toString();
    if (!lspOpen.has(key)) { lspSendOpen(client, document); return; }
    lspOpen.set(key, document.version);
    client.notify('textDocument/didChange', {textDocument: {uri: key, version: document.version}, contentChanges: [{text: document.getText()}]});
  }
  async function ensureLsp(uri?: vscode.Uri): Promise<LspClient | undefined> {
    if (!lspEnabled(uri)) return undefined;
    if (lspClient) return lspClient;
    if (lspStarting) return lspStarting;
    const folder = (uri ? vscode.workspace.getWorkspaceFolder(uri) : undefined) ?? vscode.workspace.workspaceFolders?.[0];
    const cwd = folder?.uri.fsPath ?? process.cwd();
    const executable = vscode.workspace.getConfiguration('mint', uri).get<string>('executablePath') ?? 'mint';
    const initializationOptions: Record<string, unknown> = {};
    if (vscode.workspace.getConfiguration('mint', uri).get<string>('luauEngine') === 'internal') initializationOptions.luauEngine = 'internal';
    const client = new LspClient(executable, ['lsp'], {
      cwd,
      onNotification(method, params) {
        if (method === 'textDocument/publishDiagnostics') publishLspDiagnostics(params);
        else if ((method === 'window/showMessage' || method === 'window/logMessage') && typeof params.message === 'string') output.appendLine(`[mint lsp] ${params.message}`);
      },
      onLog(line) { output.appendLine(`[mint lsp] ${line}`); },
      onExit(code) {
        output.appendLine(`[mint lsp] server exited (${String(code)})`);
        if (lspClient === client) { lspClient = undefined; lspStarting = undefined; }
        lspOpen.clear();
      },
    });
    const folderUri = folder?.uri.toString() ?? null;
    lspStarting = (async () => {
      try {
        await client.start({
          processId: process.pid,
          clientInfo: {name: 'mint-language', version: '0.1.0'},
          rootUri: folderUri,
          workspaceFolders: folder && folderUri ? [{uri: folderUri, name: folder.name}] : null,
          initializationOptions,
          capabilities: {
            general: {positionEncodings: ['utf-16']},
            workspace: {didChangeWatchedFiles: {dynamicRegistration: false}},
            textDocument: {
              publishDiagnostics: {versionSupport: true},
              hover: {contentFormat: ['markdown', 'plaintext']},
              definition: {linkSupport: false},
              completion: {completionItem: {snippetSupport: true, documentationFormat: ['markdown', 'plaintext'], labelDetailsSupport: true}},
              documentSymbol: {hierarchicalDocumentSymbolSupport: true},
              documentHighlight: {},
              inlayHint: {},
              signatureHelp: {}
            }
          }
        });
        lspClient = client;
        for (const document of vscode.workspace.textDocuments) lspSendOpen(client, document);
        return client;
      } catch (error) {
        output.appendLine(`[mint lsp] could not start: ${String(error)}`);
        lspStarting = undefined;
        client.dispose();
        return undefined;
      }
    })();
    return lspStarting;
  }
  context.subscriptions.push(
    vscode.workspace.onDidOpenTextDocument(document => {
      if (document.languageId !== 'mint') return;
      void ensureLsp(document.uri).then(client => { if (client) lspSendOpen(client, document); });
    }),
    vscode.workspace.onDidChangeTextDocument(event => {
      if (event.document.languageId !== 'mint' || event.contentChanges.length === 0) return;
      if (lspClient) lspSendChange(lspClient, event.document);
    }),
    vscode.workspace.onDidSaveTextDocument(document => {
      if (document.languageId !== 'mint' || document.uri.scheme !== 'file') return;
      const key = document.uri.toString();
      if (lspClient && lspOpen.has(key)) lspClient.notify('textDocument/didSave', {textDocument: {uri: key}});
    }),
    vscode.workspace.onDidCloseTextDocument(document => {
      const key = document.uri.toString();
      if (!lspOpen.has(key)) return;
      lspOpen.delete(key);
      lspClient?.notify('textDocument/didClose', {textDocument: {uri: key}});
      lspDiagnostics.delete(document.uri);
    })
  );

  async function selectedRoot(uri?: vscode.Uri): Promise<string | undefined> {
    const root = await projectRoot(uri ?? activeUri());
    if (!root) void vscode.window.showErrorMessage('Mint: no mint.config found for the active file or workspace.');
    return root;
  }
  async function runTask(action: 'build' | 'watch', uri?: vscode.Uri): Promise<void> {
    const root = await selectedRoot(uri); if (!root) return;
    const args = ['build', root, ...(action === 'watch' ? ['--watch'] : [])];
    const task = new vscode.Task({type:'mint', action}, vscode.TaskScope.Workspace, action === 'build' ? 'Mint: Build' : 'Mint: Watch', 'Mint',
      new vscode.ProcessExecution(setting('executablePath', uri), args, {cwd: root}), []);
    if (action === 'watch') task.isBackground = true;
    await vscode.tasks.executeTask(task);
  }
  async function applyDiagnostics(root: string, items: MintDiagnostic[], isCurrent: () => boolean): Promise<void> {
    const grouped = new Map<string, {uri: vscode.Uri; entries: MintDiagnostic[]}>();
    for (const item of items) {
      const uri = vscode.Uri.file(outputPath(root, item.file));
      const key = uri.toString(); const group = grouped.get(key) ?? {uri, entries: []};
      group.entries.push(item); grouped.set(key, group);
    }
    const sets = await Promise.all([...grouped.values()].map(async group => {
      let document: vscode.TextDocument | undefined;
      try { document = await vscode.workspace.openTextDocument(group.uri); } catch { /* retain location even if file no longer exists */ }
      const values = group.entries.map(item => {
        const line = Math.max(0, item.line - 1);
        const actualLine = document ? Math.min(line, Math.max(0, document.lineCount - 1)) : line;
        const text = document?.lineAt(actualLine).text ?? '';
        const [character, end] = document ? diagnosticColumns(text, item) : [Math.max(0, item.column - 1), Math.max(item.column, (item.end_column ?? 0) - 1)];
        const value = new vscode.Diagnostic(new vscode.Range(actualLine, character, actualLine, end), diagnosticMessage(item),
          item.severity === 'warning' ? vscode.DiagnosticSeverity.Warning : item.severity === 'info' ? vscode.DiagnosticSeverity.Information : vscode.DiagnosticSeverity.Error);
        value.code = item.code; value.source = 'Mint'; return value;
      });
      return {uri: group.uri, values};
    }));
    if (!isCurrent()) return;
    for (const uri of projectDiagnostics.get(root) ?? []) diagnostics.delete(uri);
    for (const set of sets) diagnostics.set(set.uri, set.values);
    projectDiagnostics.set(root, sets.map(set => set.uri));
  }
  async function check(uri?: vscode.Uri, quiet = false): Promise<void> {
    const root = await projectRoot(uri ?? activeUri());
    if (!root) { if (!quiet) void vscode.window.showErrorMessage('Mint: no mint.config found.'); return; }
    const sequence = (checks.get(root) ?? 0) + 1; checks.set(root, sequence);
    try {
      const result = await execute(setting('executablePath', uri), ['check', root, '--message-format', 'json'], root);
      if (checks.get(root) !== sequence) return;
      if (result.code > 1) throw new Error(result.stderr.trim() || `mint check exited ${result.code}`);
      const values = parseDiagnostics(result.stdout);
      await applyDiagnostics(root, values, () => checks.get(root) === sequence);
      if (checks.get(root) !== sequence) return;
      if (!quiet) void vscode.window.showInformationMessage(`Mint check: ${values.length} diagnostic(s).`);
    } catch (error) {
      if (checks.get(root) !== sequence) return;
      output.appendLine(`Mint check failed: ${String(error)}`);
      if (!quiet) { output.show(true); void vscode.window.showErrorMessage(`Mint check failed: ${String(error)}`); }
    }
  }
  context.subscriptions.push(
    vscode.commands.registerCommand('mint.build', (uri?: vscode.Uri) => runTask('build', uri)),
    vscode.commands.registerCommand('mint.watch', (uri?: vscode.Uri) => runTask('watch', uri)),
    vscode.commands.registerCommand('mint.check', (uri?: vscode.Uri) => check(uri)),
    vscode.workspace.onDidSaveTextDocument(document => {
      if (document.uri.scheme !== 'file') return;
      if (document.languageId === 'mint' || document.fileName.endsWith('mint.config') || document.fileName.endsWith('plugin.config')) schemas.clear();
      if (document.languageId !== 'mint' || !vscode.workspace.getConfiguration('mint', document.uri).get<boolean>('checkOnSave', true)) return;
      if (lspEnabled(document.uri)) {
        // The language server runs the saved check and publishes its findings;
        // fall back to the CLI check only when the server cannot start.
        void ensureLsp(document.uri).then(client => {
          if (client) return;
          void projectRoot(document.uri).then(root => { if (root) void check(document.uri, true); });
        });
        return;
      }
      void projectRoot(document.uri).then(root => {
        if (!root) return;
        const old = timers.get(root); if (old) clearTimeout(old);
        timers.set(root, setTimeout(() => { timers.delete(root); void check(document.uri, true); }, 350));
      });
    })
  );

  context.subscriptions.push(vscode.languages.registerCompletionItemProvider({language:'mint', scheme:'file'}, {
    async provideCompletionItems(document, position) {
      // A brand-new unsaved buffer has no file on disk yet; the store analyzes
      // whatever the document holds, so it answers here too.
      const schema = await schemas.withParent(document.uri); if (!schema) return [];
      const line = document.lineAt(position.line).text;
      const completion = connectCompletion(line, position.character, schema); if (!completion) return [];
      // The handler is a member appended after the class body. When the cursor is
      // at the very end of the document that append point is the same offset as
      // the text being replaced, and VS Code applied the two edits in an order
      // that spliced the handler into the callback (BUG F2); the plan folds them
      // into one edit in that case.
      const plan = planConnect(completion, position.line, document.lineCount,
        document.lineAt(document.lineCount - 1).text.length);
      const item = new vscode.CompletionItem(`Connect → ${completion.handler}`, vscode.CompletionItemKind.Method);
      item.detail = `Connect ${completion.signal} and add a private handler`;
      // Never let the editor's word filter hide the item: the typed text is
      // `Con`, but the item label is `Connect → _onDamaged`.
      item.filterText = `${completion.signal}:Connect`;
      item.insertText = plan.replaceText;
      item.range = new vscode.Range(position.line, plan.replaceStart, position.line, plan.replaceEnd);
      if (plan.append) {
        item.additionalTextEdits = [vscode.TextEdit.insert(
          new vscode.Position(plan.append.line, plan.append.character), completion.declaration)];
      }
      return [item];
    }
  }, ':'));

  // Remote names after `ClassName.`. A facade exports only the stubs, so the
  // only members that exist on an opposite-side class are its remotes; offering
  // anything else would suggest code the analyzer then rejects.
  //
  // BUG K: this used to pass the *current file's* schema and nothing else, so
  // the identifier before the dot was parsed and then ignored — in Hud.mint,
  // `Shop.` offered Hud's own remotes. The class named by the identifier is now
  // looked up in the project index. The index is built from `.mint` files on
  // disk, not from open documents, so it does not matter whether Shop.mint is
  // open in another tab, which is what made the old behaviour look
  // intermittent.
  context.subscriptions.push(vscode.languages.registerCompletionItemProvider({language:'mint', scheme:'file'}, {
    async provideCompletionItems(document, position) {
      const own = await schemas.withParent(document.uri); if (!own) return [];
      const line = document.lineAt(position.line).text;
      const typed = parseRemoteIdentifier(line, position.character);
      const root = await projectRoot(document.uri);
      const entries = root ? await schemas.indexed(root) : [];
      const resolved = typed ? resolveRemoteClass(typed.className, own, entries, root) : { className: '', via: 'none' as const, known: [] };
      output.appendLine(`[completion] "${typed?.className ?? ''}" after "." in ${path.basename(document.uri.fsPath)} (${own.side}, class ${own.className ?? 'none'}); ` +
        `files indexed ${entries.length}; resolved ${resolved.schema ? `${resolved.schema.className} (${resolved.schema.side}) via ${resolved.via}` : `no class (${resolved.via})`}; ` +
        `known: ${resolved.known.join(', ') || 'none'}`);
      if (!resolved.schema) return [];
      // On a client, the class the identifier names is reached through its
      // generated facade, whose surface is the replica API rather than the
      // class's own members. Offered before the remote list because the two
      // never overlap: a replicated class is `@server`, so it cannot be
      // `@client` and declare server-to-client remotes.
      const replica = replicaCompletion(line, position.character, resolved.schema, own.side);
      if (replica) {
        output.appendLine(`[completion] ${replica.className}: ${replica.items.length} replica member(s) ${replica.items.map((item) => item.name).join(', ')}`);
        const replicaRange = new vscode.Range(position.line, replica.replaceStart, position.line, replica.replaceEnd);
        return replica.items.map((entry) => {
          const item = new vscode.CompletionItem(entry.name, vscode.CompletionItemKind.Property);
          item.detail = `${replica.className}.${entry.name}${entry.detail}`;
          item.documentation = new vscode.MarkdownString(
            `The replica facade for \`${replica.className}\`, as a client sees it. Fields are read-only here; reach a replica through \`getById\` or \`onEach\`.`);
          item.range = replicaRange;
          item.filterText = entry.name;
          item.sortText = `0_${entry.name}`;
          return item;
        });
      }
      const plan = remoteCompletion(line, position.character, resolved.schema, own.side);
      if (!plan) {
        // The class was found but nothing can be offered: either the name is
        // this file's own class, where ordinary member completion applies, or
        // no remote of it survived the side/direction filter. Both are silent
        // empty popups otherwise, so both get a line.
        const why = resolved.className === own.className
          ? 'it is this file\'s own class, so ordinary member completion applies'
          : 'no callable remote survived the side/direction filter';
        output.appendLine(`[completion] ${resolved.className}: nothing offered — ${why}`);
        return [];
      }
      output.appendLine(`[completion] ${plan.className}: ${plan.items.length} callable remote(s) ${plan.items.map((item) => item.name).join(', ')}`);
      const range = new vscode.Range(position.line, plan.replaceStart, position.line, plan.replaceEnd);
      return plan.items.map((remote) => {
        const item = new vscode.CompletionItem(remote.name, vscode.CompletionItemKind.Method);
        item.detail = `${plan.className}.${remote.name}${remote.detail}`;
        item.documentation = new vscode.MarkdownString(
          `\`@remote\` on \`${plan.className}\`. The facade exports this stub, so it is the only kind of member callable from here.`);
        item.range = range;
        // The identifier typed is `Shop` but the item is `Buy`, and VS Code
        // filters items by what was typed after the dot. Without this the whole
        // list can be hidden behind word-based suggestions from the same editor.
        item.filterText = remote.name;
        item.sortText = `0_${remote.name}`;
        return item;
      });
    }
  }, '.'));

  // Schema-driven instance completion, including component-provided members and
  // simply typed interface parameters. Unknown receivers are deliberately skipped.
  context.subscriptions.push(vscode.languages.registerCompletionItemProvider({language:'mint', scheme:'file'}, {
    async provideCompletionItems(document, position) {
      const own = await schemas.withParent(document.uri), root = await projectRoot(document.uri);
      if (!own || !root) return [];
      const indexed = (await schemas.index(root)).map(entry => entry.schema);
      const candidates = indexed.map(schema => composedSchema(schema, indexed));
      const preceding = document.getText(new vscode.Range(new vscode.Position(0, 0), position));
      const plan = memberCompletion(document.lineAt(position.line).text, position.character, own, candidates, preceding);
      if (!plan) return [];
      return plan.items.map(entry => {
        const kind = entry.kind === 'method' ? vscode.CompletionItemKind.Method : entry.kind === 'signal' ? vscode.CompletionItemKind.Event : vscode.CompletionItemKind.Field;
        const item = new vscode.CompletionItem(entry.name, kind);
        item.range = new vscode.Range(position.line, plan.replaceStart, position.line, position.character);
        return item;
      });
    }
  }, '.', ':'));

  // `@remote(...)` argument names and the `to` value. Both are closed sets the
  // compiler checks, so a typo is caught in the editor instead of by `mint check`.
  context.subscriptions.push(vscode.languages.registerCompletionItemProvider({language:'mint', scheme:'file'}, {
    provideCompletionItems(document, position) {
      const line = document.lineAt(position.line).text;
      const plan = annotationCompletion(line, position.character); if (!plan) return [];
      const range = new vscode.Range(position.line, plan.replaceStart, position.line, plan.replaceEnd);
      return plan.items.map((entry) => {
        const item = new vscode.CompletionItem(entry.name, vscode.CompletionItemKind.Property);
        item.detail = entry.detail;
        item.range = range;
        return item;
      });
    }
  }, '(', '=', ' '));

  // `mintProperty` is a contributed token type (see package.json) whose
  // `semanticTokenScopes` maps to Mint TextMate scopes first and to the generic
  // property scopes only as a fallback. It is intentionally not the built-in
  // `property`: a TextMate theme or a co-installed grammar can claim `property`,
  // while `variable.other.property.mint` is ours alone.
  const legend = new vscode.SemanticTokensLegend(['mintProperty'], []);
  context.subscriptions.push(vscode.languages.registerDocumentSemanticTokensProvider({language:'mint', scheme:'file'}, {
    async provideDocumentSemanticTokens(document) {
      const builder = new vscode.SemanticTokensBuilder(legend);
      const schema = await schemas.withParent(document.uri);
      if (schema) for (const token of fieldTokens(document.getText(), schema)) builder.push(token.line, token.character, token.length, 0, 0);
      return builder.build();
    }
  }, legend));

  context.subscriptions.push(vscode.languages.registerDefinitionProvider({language:'mint', scheme:'file'}, {
    async provideDefinition(document, position) {
      const range = document.getWordRangeAtPosition(position); if (!range || !isBareReference(document.getText(), position.line, position.character)) return undefined;
      const word = document.getText(range), own = await schemas.withParent(document.uri), root = await projectRoot(document.uri);
      if (!own || !root || own.fields.some(f => f.name === word) || own.methods.some(m => m.name === word)) return undefined;
      const candidates = (await schemas.index(root)).filter(item => item.schema.className === word && visible(own.side, item.schema.side));
      candidates.sort((a, b) => Number(b.schema.side === own.side) - Number(a.schema.side === own.side));
      const target = candidates[0]; if (!target) return undefined;
      const targetDoc = await vscode.workspace.openTextDocument(target.uri);
      for (let line = 0; line < targetDoc.lineCount; line++) {
        const match = /^\s*(?:className|name|enum|struct)\s+([A-Za-z_]\w*)/.exec(targetDoc.lineAt(line).text);
        if (match?.[1] === word) { const col = targetDoc.lineAt(line).text.indexOf(word, match.index); return new vscode.Location(target.uri, new vscode.Position(line, col)); }
      }
      return new vscode.Location(target.uri, new vscode.Position(0, 0));
    }
  }));

  // Language-server features: the server owns diagnostics, hover,
  // go-to-definition, completion and the outline for Mint projects.
  context.subscriptions.push(vscode.languages.registerHoverProvider({language: 'mint', scheme: 'file'}, {
    async provideHover(document, position) {
      const client = await ensureLsp(document.uri); if (!client) return undefined;
      try {
        const result = await client.request('textDocument/hover', {
          textDocument: {uri: document.uri.toString()}, position: {line: position.line, character: position.character},
        }) as Record<string, unknown> | null;
        if (!result) return undefined;
        const contents = result.contents;
        let markdown = '';
        if (typeof contents === 'string') markdown = contents;
        else if (Array.isArray(contents)) markdown = contents.map(part => typeof part === 'string' ? part : String((part as {value?: unknown}).value ?? '')).join('\n\n');
        else if (contents && typeof contents === 'object') markdown = String((contents as {value?: unknown}).value ?? '');
        if (!markdown) return undefined;
        return new vscode.Hover(new vscode.MarkdownString(markdown), result.range ? lspRange(result.range) : undefined);
      } catch { return undefined; }
    }
  }));

  context.subscriptions.push(vscode.languages.registerDefinitionProvider({language: 'mint', scheme: 'file'}, {
    async provideDefinition(document, position) {
      const client = await ensureLsp(document.uri); if (!client) return undefined;
      try {
        const result = await client.request('textDocument/definition', {
          textDocument: {uri: document.uri.toString()}, position: {line: position.line, character: position.character},
        });
        const entries = Array.isArray(result) ? result : result ? [result] : [];
        const locations: vscode.Location[] = [];
        for (const raw of entries) {
          const entry = raw as {uri?: string; targetUri?: string; range?: unknown; targetSelectionRange?: unknown; targetRange?: unknown};
          const uri = entry.uri ?? entry.targetUri;
          const range = entry.range ?? entry.targetSelectionRange ?? entry.targetRange;
          if (uri && range) locations.push(new vscode.Location(vscode.Uri.parse(uri), lspRange(range)));
        }
        return locations.length ? locations : undefined;
      } catch { return undefined; }
    }
  }));

  context.subscriptions.push(vscode.languages.registerDocumentHighlightProvider({language: 'mint', scheme: 'file'}, {
    async provideDocumentHighlights(document, position) {
      const client = await ensureLsp(document.uri); if (!client) return undefined;
      try {
        const result = await client.request('textDocument/documentHighlight', {
          textDocument: {uri: document.uri.toString()}, position: {line: position.line, character: position.character},
        });
        if (!Array.isArray(result)) return undefined;
        return result.map(raw => {
          const entry = raw as {range?: unknown; kind?: number};
          const kind = entry.kind === 3 ? vscode.DocumentHighlightKind.Write : vscode.DocumentHighlightKind.Read;
          return new vscode.DocumentHighlight(lspRange(entry.range), kind);
        });
      } catch { return undefined; }
    }
  }));

  context.subscriptions.push(vscode.languages.registerReferenceProvider({language: 'mint', scheme: 'file'}, {
    async provideReferences(document, position, context) {
      const client = await ensureLsp(document.uri); if (!client) return undefined;
      try {
        const result = await client.request('textDocument/references', {
          textDocument: {uri: document.uri.toString()}, position: {line: position.line, character: position.character},
          context: {includeDeclaration: context.includeDeclaration},
        });
        if (!Array.isArray(result)) return undefined;
        return result.map(raw => {
          const entry = raw as {uri: string; range: unknown};
          return new vscode.Location(vscode.Uri.parse(entry.uri), lspRange(entry.range));
        });
      } catch { return undefined; }
    }
  }));

  context.subscriptions.push(vscode.languages.registerRenameProvider({language: 'mint', scheme: 'file'}, {
    async prepareRename(document, position) {
      const client = await ensureLsp(document.uri); if (!client) return undefined;
      try {
        const result = await client.request('textDocument/prepareRename', {
          textDocument: {uri: document.uri.toString()}, position: {line: position.line, character: position.character},
        }) as {range?: unknown; placeholder?: string} | null;
        if (!result?.range) return undefined;
        return {range: lspRange(result.range), placeholder: result.placeholder ?? ''};
      } catch { return undefined; }
    },
    async provideRenameEdits(document, position, newName) {
      const client = await ensureLsp(document.uri); if (!client) return undefined;
      try {
        const result = await client.request('textDocument/rename', {
          textDocument: {uri: document.uri.toString()}, position: {line: position.line, character: position.character}, newName,
        }) as {changes?: Record<string, {range: unknown; newText: string}[]>} | null;
        if (!result?.changes) return undefined;
        const edit = new vscode.WorkspaceEdit();
        for (const [uri, changes] of Object.entries(result.changes)) {
          for (const change of changes) edit.replace(vscode.Uri.parse(uri), lspRange(change.range), change.newText);
        }
        return edit;
      } catch { return undefined; }
    }
  }));

  context.subscriptions.push(vscode.languages.registerCompletionItemProvider({language: 'mint', scheme: 'file'}, {
    async provideCompletionItems(document, position) {
      const client = await ensureLsp(document.uri); if (!client) return undefined;
      try {
        const result = await client.request('textDocument/completion', {
          textDocument: {uri: document.uri.toString()}, position: {line: position.line, character: position.character},
        }) as Record<string, unknown> | null;
        if (!result) return undefined;
        const entries = Array.isArray(result) ? result : Array.isArray(result.items) ? result.items as unknown[] : [];
        const items: vscode.CompletionItem[] = [];
        for (const raw of entries) {
          const entry = raw as Record<string, unknown>;
          const rawLabel = entry.label;
          const label = typeof rawLabel === 'string' ? rawLabel : String((rawLabel as {label?: unknown} | undefined)?.label ?? '');
          if (!label) continue;
          const kind = typeof entry.kind === 'number' ? Math.max(0, Math.min(24, entry.kind - 1)) : 0;
          const item = new vscode.CompletionItem(label, kind as vscode.CompletionItemKind);
          if (typeof entry.detail === 'string') item.detail = entry.detail;
          const documentation = entry.documentation;
          if (typeof documentation === 'string') item.documentation = documentation;
          else if (documentation && typeof documentation === 'object' && typeof (documentation as {value?: unknown}).value === 'string') item.documentation = new vscode.MarkdownString((documentation as {value: string}).value);
          if (typeof entry.sortText === 'string') item.sortText = entry.sortText;
          if (typeof entry.filterText === 'string') item.filterText = entry.filterText;
          const textEdit = entry.textEdit as {range?: unknown; newText?: string} | undefined;
          const text = textEdit?.newText ?? (typeof entry.insertText === 'string' ? entry.insertText : label);
          if (entry.insertTextFormat === 2) item.insertText = new vscode.SnippetString(text);
          else item.insertText = text;
          if (textEdit?.range) item.range = lspRange(textEdit.range);
          if (Array.isArray(entry.additionalTextEdits)) {
            item.additionalTextEdits = (entry.additionalTextEdits as {range?: unknown; newText?: string}[]).map(edit =>
              vscode.TextEdit.replace(lspRange(edit.range), String(edit.newText ?? '')));
          }
          items.push(item);
        }
        return new vscode.CompletionList(items, result.isIncomplete === true);
      } catch { return undefined; }
    }
  }, '.', ':', '(', ','));

  context.subscriptions.push(vscode.languages.registerSignatureHelpProvider({language: 'mint', scheme: 'file'}, {
    async provideSignatureHelp(document, position) {
      const client = await ensureLsp(document.uri); if (!client) return undefined;
      try {
        const result = await client.request('textDocument/signatureHelp', {
          textDocument: {uri: document.uri.toString()}, position: {line: position.line, character: position.character},
        }) as {signatures?: unknown[]; activeSignature?: number; activeParameter?: number} | null;
        if (!result || !Array.isArray(result.signatures)) return undefined;
        const help = new vscode.SignatureHelp();
        help.signatures = result.signatures.map(raw => {
          const entry = (raw ?? {}) as Record<string, unknown>;
          const signature = new vscode.SignatureInformation(String(entry.label ?? ''));
          const documentation = entry.documentation;
          if (typeof documentation === 'string') signature.documentation = documentation;
          else if (documentation && typeof documentation === 'object' && typeof (documentation as {value?: unknown}).value === 'string') signature.documentation = new vscode.MarkdownString((documentation as {value: string}).value);
          if (Array.isArray(entry.parameters)) {
            signature.parameters = (entry.parameters as unknown[]).map(parameter => {
              const item = (parameter ?? {}) as Record<string, unknown>;
              const label = item.label;
              const text = typeof label === 'string' ? label : Array.isArray(label) ? label.map(String).join(', ') : '';
              const info = new vscode.ParameterInformation(text);
              if (typeof item.documentation === 'string') info.documentation = item.documentation;
              return info;
            });
          }
          return signature;
        });
        if (typeof result.activeSignature === 'number') help.activeSignature = result.activeSignature;
        if (typeof result.activeParameter === 'number') help.activeParameter = result.activeParameter;
        return help;
      } catch { return undefined; }
    }
  }, '(', ','));

  context.subscriptions.push(vscode.languages.registerInlayHintsProvider({language: 'mint', scheme: 'file'}, {
    async provideInlayHints(document: vscode.TextDocument, range: vscode.Range) {
      const client = await ensureLsp(document.uri); if (!client) return undefined;
      try {
        const result = await client.request('textDocument/inlayHint', {
          textDocument: {uri: document.uri.toString()},
          range: {start: {line: range.start.line, character: range.start.character}, end: {line: range.end.line, character: range.end.character}},
        });
        if (!Array.isArray(result)) return undefined;
        const hints: vscode.InlayHint[] = [];
        for (const raw of result) {
          const entry = (raw ?? {}) as {position?: unknown; label?: unknown; kind?: number; paddingLeft?: boolean; paddingRight?: boolean};
          const label = typeof entry.label === 'string' ? entry.label
            : Array.isArray(entry.label) ? entry.label.map(part => typeof part === 'string' ? part : String((part as {value?: unknown} | undefined)?.value ?? '')).join('') : '';
          if (!label) continue;
          const kind = entry.kind === 1 ? vscode.InlayHintKind.Type : entry.kind === 2 ? vscode.InlayHintKind.Parameter : undefined;
          const at = (entry.position ?? {}) as {line?: number; character?: number};
          const hint = new vscode.InlayHint(new vscode.Position(Math.max(0, Number(at.line) || 0), Math.max(0, Number(at.character) || 0)), label, kind);
          hint.paddingLeft = entry.paddingLeft === true;
          hint.paddingRight = entry.paddingRight === true;
          hints.push(hint);
        }
        return hints;
      } catch { return undefined; }
    }
  }));

  context.subscriptions.push(vscode.languages.registerDocumentFormattingEditProvider({language: 'mint', scheme: 'file'}, {
    async provideDocumentFormattingEdits(document, options) {
      const client = await ensureLsp(document.uri); if (!client) return undefined;
      try {
        const result = await client.request('textDocument/formatting', {
          textDocument: {uri: document.uri.toString()},
          options: {tabSize: options.tabSize, insertSpaces: options.insertSpaces},
        });
        if (!Array.isArray(result)) return undefined;
        return result.map(raw => {
          const entry = (raw ?? {}) as {range?: unknown; newText?: string};
          return vscode.TextEdit.replace(lspRange(entry.range), String(entry.newText ?? ''));
        });
      } catch { return undefined; }
    }
  }));

  context.subscriptions.push(vscode.languages.registerCodeActionsProvider({language: 'mint', scheme: 'file'}, {
    async provideCodeActions(document, range, context) {
      const client = await ensureLsp(document.uri); if (!client) return undefined;
      try {
        const severity = (value: vscode.DiagnosticSeverity): number => value === vscode.DiagnosticSeverity.Error ? 1
          : value === vscode.DiagnosticSeverity.Warning ? 2 : value === vscode.DiagnosticSeverity.Information ? 3 : 4;
        const diagnostics = context.diagnostics.map(diagnostic => ({
          range: {start: {line: diagnostic.range.start.line, character: diagnostic.range.start.character}, end: {line: diagnostic.range.end.line, character: diagnostic.range.end.character}},
          severity: severity(diagnostic.severity),
          code: typeof diagnostic.code === 'object' ? diagnostic.code.value : diagnostic.code,
          source: diagnostic.source,
          message: diagnostic.message,
        }));
        const result = await client.request('textDocument/codeAction', {
          textDocument: {uri: document.uri.toString()},
          range: {start: {line: range.start.line, character: range.start.character}, end: {line: range.end.line, character: range.end.character}},
          context: {diagnostics, only: context.only ? [context.only.value] : undefined},
        });
        if (!Array.isArray(result)) return undefined;
        const actions: vscode.CodeAction[] = [];
        for (const raw of result) {
          const entry = (raw ?? {}) as {title?: string; kind?: string; isPreferred?: boolean; edit?: {changes?: Record<string, {range: unknown; newText: string}[]>}};
          if (typeof entry.title !== 'string') continue;
          const action = new vscode.CodeAction(entry.title, entry.kind === 'quickfix' ? vscode.CodeActionKind.QuickFix : undefined);
          if (entry.isPreferred === true) action.isPreferred = true;
          const changes = entry.edit?.changes;
          if (changes) {
            const edit = new vscode.WorkspaceEdit();
            for (const [uri, edits] of Object.entries(changes)) {
              for (const change of edits) edit.replace(vscode.Uri.parse(uri), lspRange(change.range), change.newText);
            }
            action.edit = edit;
          }
          actions.push(action);
        }
        return actions;
      } catch { return undefined; }
    }
  }, {providedCodeActionKinds: [vscode.CodeActionKind.QuickFix]}));

  context.subscriptions.push(vscode.languages.registerDocumentSymbolProvider({language: 'mint', scheme: 'file'}, {
    async provideDocumentSymbols(document) {
      const client = await ensureLsp(document.uri); if (!client) return undefined;
      try {
        const result = await client.request('textDocument/documentSymbol', {textDocument: {uri: document.uri.toString()}});
        if (!Array.isArray(result)) return undefined;
        const convert = (list: unknown[]): vscode.DocumentSymbol[] => list.map(raw => {
          const entry = raw as Record<string, unknown>;
          const range = lspRange(entry.range);
          const selection = entry.selectionRange ? lspRange(entry.selectionRange) : range;
          const symbol = new vscode.DocumentSymbol(String(entry.name ?? ''), String(entry.detail ?? ''),
            Math.max(1, Math.min(26, typeof entry.kind === 'number' ? entry.kind : 13)) as vscode.SymbolKind, range, selection);
          if (Array.isArray(entry.children)) symbol.children = convert(entry.children);
          return symbol;
        });
        return convert(result);
      } catch { return undefined; }
    }
  }));

  context.subscriptions.push(vscode.commands.registerCommand('mint.mapError', async () => {
    const root = await selectedRoot(); if (!root) return;
    const raw = await vscode.window.showInputBox({title:'Mint: Map Roblox Error', prompt:'Paste a Roblox stack location or generated .luau path:line[:column]'});
    if (!raw) return;
    const trace = parseTrace(raw);
    if (!trace) { void vscode.window.showErrorMessage('Mint: could not parse the stack location.'); return; }
    try {
      let file = trace.path;
      if (!/\.luau?$/i.test(file)) {
        const config = await fs.readFile(path.join(root, 'mint.config'), 'utf8');
        const project = /^\s*project\s*=\s*(.*?)\s*(?:--.*)?$/m.exec(config)?.[1] || 'default.project.json';
        const map = await execute(setting('rojoPath'), ['sourcemap', project], root, 30_000);
        if (map.code !== 0) throw new Error(map.stderr || 'Rojo sourcemap failed');
        const resolved = resolveRojoPath(JSON.parse(map.stdout) as RojoNode, file);
        if (!resolved) throw new Error('Roblox path was not found uniquely in the Rojo sourcemap. Paste a generated .luau path instead.');
        file = resolved;
      }
      const generated = outputPath(root, file);
      const mapped = await execute(setting('executablePath'), ['map', `${generated}:${trace.line}:${trace.column}`], root, 30_000);
      if (mapped.code !== 0) throw new Error(mapped.stderr || 'mint map failed');
      const location = parseTrace(mapped.stdout.trim());
      if (!location) throw new Error('mint map returned an invalid location');
      const doc = await vscode.workspace.openTextDocument(vscode.Uri.file(outputPath(root, location.path)));
      const line = Math.min(Math.max(0, location.line - 1), Math.max(0, doc.lineCount - 1));
      const column = utf16Column(doc.lineAt(line).text, location.column);
      const editor = await vscode.window.showTextDocument(doc);
      const position = new vscode.Position(line, column); editor.selection = new vscode.Selection(position, position);
      editor.revealRange(new vscode.Range(position, position), vscode.TextEditorRevealType.InCenter);
    } catch (error) { void vscode.window.showErrorMessage(`Mint map: ${String(error)}`); }
  }));
}
export function deactivate(): void { /* VS Code disposes subscriptions. */ }
