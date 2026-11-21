import type { MintSchema, Parameter } from './schema';
import { callableRemotes } from './remoteClass';
export interface ConnectCompletion { signal: string; start: number; end: number; insertion: string; handler: string; declaration: string }
/**
 * Decide how to apply a completion: the callback replaces the typed member text,
 * and the handler declaration is appended after the class body.
 *
 * Both edits are expressed against the document *as it is now*, and VS Code
 * validates every position against that document — a position one line past the
 * end is silently clamped onto the last line. So when the cursor sits at the end
 * of the last line (a `Damaged:Con` typed below the final member), an
 * "end of document" insert and the replacement of `Con` target the same offset.
 * VS Code applied the insert first, which spliced the handler into the middle of
 * the callback (BUG F2). In exactly that case the two edits are folded into one
 * replacement, so there is a single, unambiguous edit.
 *
 * In every other case they stay separate: the declaration is appended at the end
 * of the last line, which is after the class body because a Mint class body ends
 * at end of file.
 */
export interface ConnectPlan {
  replaceStart: number;
  replaceEnd: number;
  replaceText: string;
  /** Where the declaration goes, or `null` when it is folded into `replaceText`. */
  append: { line: number; character: number } | null;
}
export function planConnect(completion: ConnectCompletion, cursorLine: number, lineCount: number, lastLineLength: number): ConnectPlan {
  const atDocumentEnd = cursorLine === lineCount - 1 && completion.end === lastLineLength;
  if (atDocumentEnd) {
    // The declaration already starts with a blank line, which separates the two
    // members once the callback has been closed.
    return {
      replaceStart: completion.start,
      replaceEnd: completion.end,
      replaceText: completion.insertion + completion.declaration,
      append: null,
    };
  }
  return {
    replaceStart: completion.start,
    replaceEnd: completion.end,
    replaceText: completion.insertion,
    append: { line: lineCount - 1, character: lastLineLength },
  };
}
function signature(params: Parameter[]): string {
  return params.map(param => `${param.name}${param.type ? `: ${param.type}` : ''}`).join(', ');
}
/**
 * Generate a callback plus a separate private method with an intentionally blank body line.
 *
 * Only the current line is consulted, because the rest of the buffer is usually
 * what made the compiler bail: completion has to work on an incomplete line,
 * anywhere in a body, in any member order, and in a file that was never saved.
 * `character` is a UTF-16 column, matching VS Code.
 */
export function connectCompletion(line: string, character: number, schema: MintSchema): ConnectCompletion | undefined {
  const prefix = line.slice(0, character);
  if (prefix.includes('--')) return undefined;
  // `Hit:` is the moment the trigger fires, so the member prefix may be empty.
  const found = /(?:\bself\.)?\b([A-Za-z_][A-Za-z0-9_]*):(?:C(?:o(?:n(?:n(?:e(?:c(?:t)?)?)?)?)?)?)?$/.exec(prefix);
  if (!found) return undefined;
  const signal = schema.signals.find(s => s.name === found[1]);
  if (!signal || !Array.isArray(signal.params) || signal.params.some(p => !/^[A-Za-z_]\w*$/.test(p.name))) return undefined;
  const base = `_on${signal.name[0].toUpperCase()}${signal.name.slice(1)}`;
  const members = new Set([...schema.methods, ...schema.fields, ...schema.signals].map(member => member.name));
  let handler = base; let suffix = 2;
  while (members.has(handler)) handler = `${base}${suffix++}`;
  const occupied = new Set(members);
  const params = signal.params.map(param => {
    let name = param.name;
    if (occupied.has(name)) {
      const alt = `${name}Arg`; name = alt; let count = 2;
      while (occupied.has(name)) name = `${alt}${count++}`;
    }
    occupied.add(name); return {...param, name};
  });
  const names = params.map(p => p.name).join(', ');
  const colon = prefix.lastIndexOf(':');
  return {
    signal: signal.name, start: colon + 1, end: character,
    insertion: `Connect(function(${names})\n\t${handler}(${names})\nend)`,
    handler, declaration: `\n\nprivate func ${handler}(${signature(params)})\n\nend\n`
  };
}

/**
 * Completion of a remote name after `ClassName.`.
 *
 * A facade exports only its stubs, so the only members that exist on an
 * opposite-side class are the remotes. Offering anything else would suggest
 * code the analyzer then rejects, so this deliberately returns only methods
 * carrying `@remote`.
 */
export interface RemoteCompletion {
  /** The identifier the user typed, e.g. `Shop`. */
  className: string;
  /** Where the member text after the dot starts. */
  replaceStart: number;
  replaceEnd: number;
  items: { name: string; detail: string }[];
}
/**
 * The `Ident.` a completion is happening after, or undefined.
 *
 * Shared with the provider, which needs the identifier *before* it can choose a
 * schema — two copies of this regex would let the class that is looked up and
 * the class that is completed drift apart.
 */
export function parseRemoteIdentifier(
  line: string, character: number,
): { className: string; typed: string; start: number } | undefined {
  const before = line.slice(0, character);
  const match = /([A-Za-z_][A-Za-z0-9_]*)\.([A-Za-z0-9_]*)$/.exec(before);
  if (!match) return undefined;
  return {className: match[1], typed: match[2], start: character - match[2].length};
}
export function remoteCompletion(
  line: string, character: number, schema: MintSchema, from?: MintSchema['side'],
): RemoteCompletion | undefined {
  // Look back from the cursor for `Ident.` immediately before it.
  const parsed = parseRemoteIdentifier(line, character);
  if (!parsed) return undefined;
  const {className, typed} = parsed;
  // The schema describes *this* file's class (`Shop` in Shop.mint). A member
  // completion for that class comes from the ordinary schema path; this one is
  // for reaching a class on the other side, whose schema the caller supplies.
  if (className === schema.className && schema.methods.every((method) => !method.remote)) {
    return undefined;
  }
  // Filtering here rather than leaving it to the client keeps the advertised
  // set equal to what `replaceStart`/`replaceEnd` will overwrite. `from` is the
  // *calling* file's side: through a facade only the direction opposite the
  // declaring class is invocable, so a server file reaching `Hud.Announce`
  // must be offered a server-to-client remote, not a client-to-server one.
  // Without `from` nothing is filtered, which is what a direct caller testing
  // the identifier parsing wants.
  const wanted = typed.toLowerCase();
  const candidates = from === undefined ? schema.methods.filter((method) => !!method.remote) : callableRemotes(schema, from);
  const items = candidates
    .filter((method) => method.name.toLowerCase().startsWith(wanted))
    .map((method) => {
      const remote = method.remote!;
      const params = method.params
        .filter((param) => param.name !== 'player')
        .map((param) => `${param.name}: ${param.type ?? 'any'}`)
        .join(', ');
      const direction = remote.direction === 'clientToServer' ? 'client to server' : 'server to client';
      return { name: method.name, detail: `(${params}) — @remote ${direction}` };
    });
  if (items.length === 0) return undefined;
  return {
    className,
    replaceStart: parsed.start,
    replaceEnd: character,
    items,
  };
}

/**
 * Completion of the client-side replica API after `ClassName.`.
 *
 * On a client, `Enemy` is not the class — it is the generated facade module, and
 * its surface is the replica type: `getAll`, `getById`, `count`, `onEach`, the
 * two live signals `Added`/`Removed`, plus (on a replica) the replicated fields,
 * `<Field>Changed` and `Destroyed`. None of those exist in the class schema the
 * class file prints, so without this the popup is empty for exactly the API the
 * R2 docs tell a client author to write.
 *
 * `side` is the *calling* file's side. The replica API is client-only, so a
 * server file is offered nothing: `Enemy.getAll` does not exist there.
 */
export function replicaCompletion(
  line: string, character: number, schema: MintSchema, side: MintSchema['side'],
): RemoteCompletion | undefined {
  const parsed = parseRemoteIdentifier(line, character);
  if (!parsed) return undefined;
  if (side !== 'client' || schema.side !== 'server') return undefined;
  // `mint schema` answers for one file and cannot build the project IR, so the
  // class key is absent here even on a class that replicates. The annotations
  // are the same test `replication::is_replicated` applies, and they are what
  // the one-file schema does carry.
  const replicates = (schema.annotations ?? []).includes('replicated')
    || schema.fields.some((field) => (field.annotations ?? []).includes('replicated'));
  if (!replicates) return undefined;
  const typed = parsed.typed.toLowerCase();
  const replicable = schema.fields.filter((field) => (field.annotations ?? []).includes('replicated') && !field.static && !field.private);
  const items = [
    { name: 'getAll', detail: '(): {replica} — snapshot of every live replica' },
    { name: 'getById', detail: '(id): replica? — one replica by Id' },
    { name: 'count', detail: '(): number — replicas currently on this client' },
    { name: 'onEach', detail: '(fn): Connection — existing replicas now, future ones later' },
    { name: 'Added', detail: 'signal(replica) — fires after a batch applies' },
    { name: 'Removed', detail: 'signal(replica) — fires after a Destroy batch applies' },
    ...replicable.map((field) => ({
      name: field.name,
      detail: `: ${field.type ?? 'any'} — read-only on a replica (use getById/onEach to reach one)`,
    })),
  ].filter((item) => item.name.toLowerCase().startsWith(typed));
  if (items.length === 0) return undefined;
  return {className: parsed.className, replaceStart: parsed.start, replaceEnd: character, items};
}
export interface AnnotationCompletion {
  /** Where the typed argument text starts, so the item replaces exactly it. */
  replaceStart: number;
  replaceEnd: number;
  items: { name: string; detail: string }[];
}

/**
 * Completion of `@remote(...)` argument names, and of the `to` value.
 *
 * Both are closed sets the compiler checks, so offering them from the editor
 * catches a typo before `mint check` does. The parser reports a bad value as
 * `MINT1006`, which is a slow way to learn that the only spellings are
 * `player`, `all` and `except`.
 */
export function annotationCompletion(line: string, character: number): AnnotationCompletion | undefined {
  const before = line.slice(0, character);
  // `to = <partial>` inside the parentheses: only the three targets.
  const target = /@remote\([^)]*\bto\s*=\s*([A-Za-z]*)$/.exec(before);
  if (target) {
    const typed = target[1];
    const wanted = typed.toLowerCase();
    const items = [
      { name: 'player', detail: 'to one player (the default)' },
      { name: 'all', detail: 'to every player' },
      { name: 'except', detail: 'to every player but one' },
    ].filter((item) => item.name.startsWith(wanted));
    if (items.length === 0) return undefined;
    return { replaceStart: character - typed.length, replaceEnd: character, items };
  }
  // `@replicated(rate = 20, chunk = 50)`: the class-level options. `@replicated`
  // on a field takes no arguments, so this only offers them on the header form,
  // where the two keys are otherwise undiscoverable.
  const replicated = /@replicated\(([^)]*)$/.exec(before);
  if (replicated) {
    const typed = /([A-Za-z_][A-Za-z0-9_]*)?$/.exec(replicated[1])?.[1] ?? '';
    const wanted = typed.toLowerCase();
    const items = [
      { name: 'rate', detail: 'flush rate in Hz for this class (1 to 120)' },
      { name: 'chunk', detail: 'objects per snapshot message for this class' },
    ].filter((item) => item.name.startsWith(wanted));
    if (items.length === 0) return undefined;
    return { replaceStart: character - typed.length, replaceEnd: character, items };
  }
  // `@remote(<partial>`: the argument names, plus the `param = { ... }` form for
  // a per-parameter limit, which is the one that has no other discoverable
  // spelling (a dotted key is rejected).
  const args = /@remote\(([^)]*)$/.exec(before);
  if (!args) return undefined;
  const typed = /([A-Za-z_][A-Za-z0-9_]*)?$/.exec(args[1])?.[1] ?? '';
  const wanted = typed.toLowerCase();
  const items = [
    { name: 'to', detail: 'player | all | except (server to client only)' },
    { name: 'timeout', detail: 'client wait for a request, in seconds' },
    { name: 'reliable', detail: 'false sends over UnreliableRemoteEvent' },
  ].filter((item) => item.name.startsWith(wanted));
  if (items.length === 0) return undefined;
  return { replaceStart: character - typed.length, replaceEnd: character, items };
}

export interface MemberCompletion { replaceStart: number; items: {name: string; kind: 'field' | 'method' | 'signal'}[] }
/** Members on self or a simply typed parameter. Never guesses an unknown receiver. */
export function memberCompletion(line: string, character: number, own: MintSchema, candidates: MintSchema[], preceding: string): MemberCompletion | undefined {
  const match = /\b([A-Za-z_]\w*)[.:]([A-Za-z0-9_]*)$/.exec(line.slice(0, character));
  if (!match) return undefined;
  const [, receiver, typed] = match;
  let target: MintSchema | undefined = own;
  if (receiver !== 'self') {
    const lines = preceding.split('\n');
    let index = lines.length - 1;
    while (index >= 0 && !/\b(?:func|function)\s+\w+\s*\(/.test(lines[index])) index--;
    if (index < 0) return undefined;
    const header = lines[index];
    const escaped = receiver.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    if (new RegExp(`\\blocal\\s+${escaped}\\b`).test(lines.slice(index + 1).join('\n'))) return undefined;
    const parameter = new RegExp(`(?:\\(|,)\\s*${escaped}\\s*:\\s*([A-Za-z_]\\w*)\\??\\s*(?:,|\\))`).exec(header);
    if (!parameter) return undefined;
    target = candidates.find(candidate => candidate.className === parameter[1] && (candidate.side === 'shared' || candidate.side === own.side));
  }
  if (!target) return undefined;
  const selected = line[character - typed.length - 1];
  const entries: {name: string; kind: 'field' | 'method' | 'signal'}[] = [];
  if (selected === '.') {
    entries.push(...target.fields.filter(field => !field.private || receiver === 'self').map(field => ({name:field.name, kind:'field' as const})));
    entries.push(...target.signals.map(signal => ({name:signal.name, kind:'signal' as const})));
  }
  entries.push(...target.methods.filter(method => method.kind !== 'private' || receiver === 'self').map(method => ({name:method.name, kind:'method' as const})));
  const unique = new Map(entries.filter(item => item.name.startsWith(typed)).map(item => [item.name, item]));
  return {replaceStart: character - typed.length, items: [...unique.values()]};
}
