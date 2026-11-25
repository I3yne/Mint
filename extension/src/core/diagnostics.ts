export interface MintDiagnostic {
  code: string; severity: 'error' | 'warning' | 'info'; message: string; file: string;
  line: number; column: number; fix?: string; related?: string[]; generated?: boolean;
  /** The column just past the marked text on `line`; equal to `column` for a position. */
  end_column?: number;
  /** How sure Mint is (schema version 2). Absent in version 1 output. */
  certainty?: 'definite' | 'probable' | 'possible';
  applicability?: 'machine_applicable' | 'maybe_incorrect' | 'none';
  /** What may be wrong when Mint is not sure; such a diagnostic has no fix. */
  causes?: string[];
  /** Extra facts, for example which setting made a lint an error. */
  notes?: string[];
  /** Present when the diagnostic is a lint, whose level the project chooses. */
  lint?: { name: string; category: string };
}
/** The highest `mint check --message-format json` schema version this extension reads. */
export const SUPPORTED_SCHEMA_VERSION = 2;
/**
 * Read `mint check --message-format json`. Version 1 was a bare array; version 2
 * is `{schema_version, diagnostics}` and adds certainty, applicability and causes.
 * A newer version than this extension knows is refused rather than half-read.
 */
export function parseDiagnostics(text: string): MintDiagnostic[] {
  let value: unknown = JSON.parse(text);
  if (value && typeof value === 'object' && !Array.isArray(value)) {
    const document = value as Record<string, unknown>;
    if (!Number.isInteger(document.schema_version) || !Array.isArray(document.diagnostics)) throw new Error('mint check did not return a diagnostic document');
    if ((document.schema_version as number) > SUPPORTED_SCHEMA_VERSION) throw new Error(`mint check returned schema version ${String(document.schema_version)}; this extension reads up to ${SUPPORTED_SCHEMA_VERSION}. Update the Mint extension.`);
    value = document.diagnostics;
  }
  if (!Array.isArray(value)) throw new Error('mint check did not return a diagnostic array');
  const strings = (x: unknown): boolean => x === undefined || (Array.isArray(x) && x.every(item => typeof item === 'string'));
  return value.map((item: unknown): MintDiagnostic => {
    if (!item || typeof item !== 'object') throw new Error('invalid Mint diagnostic');
    const d = item as Record<string, unknown>;
    if (typeof d.code !== 'string' || typeof d.message !== 'string' || typeof d.file !== 'string' ||
        !['error', 'warning', 'info'].includes(String(d.severity)) ||
        !Number.isInteger(d.line) || (d.line as number) < 1 || !Number.isInteger(d.column) || (d.column as number) < 1 ||
        (d.end_column !== undefined && (!Number.isInteger(d.end_column) || (d.end_column as number) < 1)) ||
        !strings(d.related) || !strings(d.causes) || !strings(d.notes) ||
        (d.certainty !== undefined && !['definite', 'probable', 'possible'].includes(String(d.certainty)))) {
      throw new Error('invalid Mint diagnostic fields');
    }
    return d as unknown as MintDiagnostic;
  });
}
/** Mint columns count Unicode scalar values; VS Code positions count UTF-16 units. */
export function utf16Column(line: string, oneBasedColumn: number): number {
  return Array.from(line).slice(0, Math.max(0, oneBasedColumn - 1)).join('').length;
}
/**
 * The UTF-16 range a diagnostic marks on its line: up to `end_column` when Mint
 * reports one, otherwise the single character at `column`. Never past the line.
 */
export function diagnosticColumns(line: string, d: Pick<MintDiagnostic, 'column' | 'end_column'>): [number, number] {
  const start = Math.min(line.length, utf16Column(line, d.column));
  const one = Math.min(line.length, start + (Array.from(line.slice(start))[0]?.length ?? 0));
  if (d.end_column === undefined || d.end_column <= d.column) return [start, one];
  return [start, Math.max(one, Math.min(line.length, utf16Column(line, d.end_column)))];
}
export function diagnosticMessage(d: MintDiagnostic): string {
  const lines = [d.message + (d.generated ? ' (generated code)' : '')];
  // A fix is shown only when Mint is sure. Otherwise the possible causes are
  // listed, so that a guess is never presented as an instruction.
  const sure = d.certainty === undefined || d.certainty === 'definite';
  if (sure && d.fix) lines.push(`Fix: ${d.fix}`);
  if (!sure && d.causes?.length) {
    lines.push('Possible causes (Mint cannot tell which applies):');
    for (const cause of d.causes) lines.push(`  - ${cause}`);
  }
  for (const note of d.notes ?? []) lines.push(`Note: ${note}`);
  for (const related of d.related ?? []) lines.push(`Related: ${related}`);
  return lines.join('\n');
}
