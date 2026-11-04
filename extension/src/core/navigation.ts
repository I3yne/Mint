import path from 'node:path';
export interface Location { path: string; line: number; column: number }
export interface RojoNode { name: string; filePaths?: string[]; children?: RojoNode[] }
/** Accept ordinary paths and Roblox Output's `Script '...', Line N` form. */
export function parseTrace(input: string): Location | undefined {
  const script = /Script\s+['"]([^'"]+)['"]\s*,\s*Line\s+(\d+)(?:\s*,\s*Column\s+(\d+))?/i.exec(input);
  if (script) return { path: script[1], line: Number(script[2]), column: Number(script[3] ?? 1) };
  const line = input.trim().split(/\r?\n/, 1)[0];
  const match = /^(.+?):(\d+)(?::(\d+))?(?:\s*:.*)?$/.exec(line);
  if (!match) return undefined;
  const location = { path: match[1].replace(/^['"]|['"]$/g, ''), line: Number(match[2]), column: Number(match[3] ?? 1) };
  return location.line > 0 && location.column > 0 ? location : undefined;
}
/** Exact DataModel paths first, then an unambiguous suffix (e.g. PlayerScripts). */
export function resolveRojoPath(root: RojoNode, robloxPath: string): string | undefined {
  const query = robloxPath.replace(/^game\./i, '').split('.').filter(Boolean);
  if (!query.length) return undefined;
  const matches: {segments: string[]; file: string}[] = [];
  // Root is the DataModel, not part of the runtime instance path.
  for (const child of root.children ?? []) {
    function walk(node: RojoNode, segments: string[]): void {
      const here = [...segments, node.name];
      const file = node.filePaths?.find(file => /\.luau?$/i.test(file));
      if (file) matches.push({segments: here, file});
      for (const next of node.children ?? []) walk(next, here);
    }
    walk(child, []);
  }
  const exact = matches.filter(entry => entry.segments.join('.') === query.join('.'));
  if (exact.length === 1) return exact[0].file;
  for (let length = query.length; length >= 2; length--) {
    const suffix = query.slice(-length).join('.');
    const found = matches.filter(entry => entry.segments.slice(-length).join('.') === suffix);
    if (found.length === 1) return found[0].file;
    if (found.length > 1) return undefined;
  }
  return undefined;
}
export function outputPath(root: string, file: string): string {
  return path.isAbsolute(file) ? file : path.resolve(root, file);
}
