import * as path from 'node:path';
/** Public, versioned subset of `mint schema` consumed by editor features. */
export interface Parameter { name: string; type: string | null; default?: string | null }
export interface Signal { name: string; params: Parameter[]; line: number }
export interface Field {
  name: string; type: string | null; private: boolean; static: boolean; reactive: boolean; line: number;
  annotations?: string[];
  /** Bit position in the replication field mask; present only on a replicated field. */
  replicationIndex?: number;
  /** Type implied by a `:=` initializer, when it can be inferred. */
  inferredType?: string;
}
/** Present only on a `@remote` method; filled from the annotation, the IR, or both. */
export interface RemoteInfo {
  qualifiedName: string;
  direction: 'clientToServer' | 'serverToClient';
  kind?: 'event' | 'request' | null;
  target?: 'player' | 'all' | 'except' | null;
}
export interface Method {
  name: string; params: Parameter[]; line: number; kind?: string; annotations?: string[];
  annotationsArgs?: Record<string, string>; remote?: RemoteInfo | null;
}
export interface MintSchema {
  schemaVersion: number; name: string; file: string; side: 'shared' | 'server' | 'client';
  className: string | null; parent: string; fields: Field[]; signals: Signal[]; methods: Method[];
  fileKind?: 'interface';
  /** Header annotations (`server`, `replicated`, …), from the one-file schema. */
  annotations?: string[];
  /** Wire class key; present only when this class replicates. */
  replicationId?: number;
  components?: {target: string; isPath: boolean}[];
  implements?: {name: string}[];
  requirements?: {name: string; kind: 'var' | 'func'; typeName?: string; params?: Parameter[]; line: number}[];
}
/**
 * Parse the JSON printed by `mint schema`.
 *
 * Declarations only: a schema that arrives with a member array missing is
 * treated as empty for that collection rather than discarded, so one odd
 * collection cannot disable completion and semantic colours for the whole file.
 */
export function parseSchema(text: string): MintSchema {
  const value: unknown = JSON.parse(text);
  if (!value || typeof value !== 'object') throw new Error('Mint schema is not an object');
  const data = value as Record<string, unknown>;
  if (data.schemaVersion !== 1 || typeof data.name !== 'string' || typeof data.file !== 'string' ||
      !['shared', 'server', 'client'].includes(String(data.side)) || typeof data.parent !== 'string' ||
      !(data.className === null || typeof data.className === 'string')) {
    throw new Error('Unsupported or incomplete Mint schema');
  }
  const collection = (key: 'fields' | 'signals' | 'methods'): unknown[] => {
    const raw = data[key];
    if (raw === undefined || raw === null) return [];
    if (!Array.isArray(raw)) throw new Error(`Mint schema '${key}' is not an array`);
    return raw;
  };
  const result = {...data, fields: collection('fields'), signals: collection('signals'), methods: collection('methods')};
  for (const [key, items] of [['fields', result.fields], ['signals', result.signals], ['methods', result.methods]] as const) {
    if (items.some(item => !item || typeof item !== 'object' || typeof (item as {name?: unknown}).name !== 'string')) {
      throw new Error(`Invalid Mint schema member in '${key}'`);
    }
  }
  for (const item of result.signals as {params?: unknown}[]) {
    if (!Array.isArray(item.params)) item.params = [];
  }
  return result as unknown as MintSchema;
}
export function visible(from: MintSchema['side'], target: MintSchema['side']): boolean {
  return target === 'shared' || from === target;
}

/** Resolve visible component/parent members without following malformed cycles. */
export function composedSchema(own: MintSchema, candidates: MintSchema[]): MintSchema {
  const seen = new Set<MintSchema>();
  const fields = new Map<string, Field>(), signals = new Map<string, Signal>(), methods = new Map<string, Method>();
  const add = (schema: MintSchema, inherited: boolean): void => {
    if (seen.has(schema)) return;
    seen.add(schema);
    const find = (name: string): MintSchema | undefined => candidates.find(c => c.className === name && visible(own.side, c.side));
    if (!['Object', 'System', 'Component'].includes(schema.parent)) { const parent = find(schema.parent); if (parent) add(parent, true); }
    for (const component of schema.components ?? []) {
      let target: MintSchema | undefined;
      if (component.isPath) {
        const current = schema.file.replace(/\\/g, '/');
        let relative = component.target.replace(/\\/g, '/');
        if (!path.posix.extname(relative)) relative += '.mint';
        if (!path.posix.isAbsolute(relative) && !/^[A-Za-z]:/.test(relative)) {
          const expected = path.posix.normalize(path.posix.join(path.posix.dirname(current), relative));
          target = candidates.find(candidate => path.posix.normalize(candidate.file.replace(/\\/g, '/')) === expected && visible(own.side, candidate.side));
        }
      } else {
        target = find(component.target);
      }
      if (target?.parent === 'Component') add(target, true);
    }
    for (const field of schema.fields) if (!inherited || !field.private) fields.set(field.name, field);
    for (const signal of schema.signals) signals.set(signal.name, signal);
    for (const method of schema.methods) if (!inherited || method.kind !== 'private') methods.set(method.name, method);
    if (!inherited && schema.parent === 'Component') for (const req of schema.requirements ?? []) {
      if (req.kind === 'var' && !fields.has(req.name)) fields.set(req.name, {name:req.name, type:req.typeName ?? null, private:false, static:false, reactive:false, line:req.line});
      if (req.kind === 'func' && !methods.has(req.name)) methods.set(req.name, {name:req.name, params:req.params ?? [], line:req.line});
    }
  };
  add(own, false);
  return {...own, fields:[...fields.values()], signals:[...signals.values()], methods:[...methods.values()]};
}
