import type { MintSchema, Parameter } from './schema';
export interface ConnectCompletion { signal: string; start: number; end: number; insertion: string; handler: string; declaration: string }
function signature(params: Parameter[]): string {
  return params.map(param => `${param.name}${param.type ? `: ${param.type}` : ''}`).join(', ');
}
/** Generate a callback plus a separate private method with an intentionally blank body line. */
export function connectCompletion(line: string, character: number, schema: MintSchema): ConnectCompletion | undefined {
  const prefix = line.slice(0, character);
  if (prefix.includes('--')) return undefined;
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
      const base = `${name}Arg`; name = base; let suffix = 2;
      while (occupied.has(name)) name = `${base}${suffix++}`;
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
