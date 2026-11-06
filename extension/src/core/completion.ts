import type { MintSchema, Parameter } from './schema';
export interface ConnectCompletion { signal: string; start: number; end: number; insertion: string; handler: string; declaration: string }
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
