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
  name: string; params: Parameter[]; line: number; annotations?: string[];
  annotationsArgs?: Record<string, string>; remote?: RemoteInfo | null;
}
export interface MintSchema {
  schemaVersion: number; name: string; file: string; side: 'shared' | 'server' | 'client';
  className: string | null; parent: string; fields: Field[]; signals: Signal[]; methods: Method[];
  /** Header annotations (`server`, `replicated`, …), from the one-file schema. */
  annotations?: string[];
  /** Wire class key; present only when this class replicates. */
  replicationId?: number;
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
