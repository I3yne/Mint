export interface MintDiagnostic {
  code: string; severity: 'error' | 'warning' | 'info'; message: string; file: string;
  line: number; column: number; fix?: string; related?: string[]; generated?: boolean;
}
export function parseDiagnostics(text: string): MintDiagnostic[] {
  const value: unknown = JSON.parse(text);
  if (!Array.isArray(value)) throw new Error('mint check did not return a diagnostic array');
  return value.map((item: unknown): MintDiagnostic => {
    if (!item || typeof item !== 'object') throw new Error('invalid Mint diagnostic');
    const d = item as Record<string, unknown>;
    if (typeof d.code !== 'string' || typeof d.message !== 'string' || typeof d.file !== 'string' ||
        !['error', 'warning', 'info'].includes(String(d.severity)) ||
        !Number.isInteger(d.line) || (d.line as number) < 1 || !Number.isInteger(d.column) || (d.column as number) < 1 ||
        (d.related !== undefined && (!Array.isArray(d.related) || d.related.some(x => typeof x !== 'string')))) {
      throw new Error('invalid Mint diagnostic fields');
    }
    return d as unknown as MintDiagnostic;
  });
}
/** Mint columns count Unicode scalar values; VS Code positions count UTF-16 units. */
export function utf16Column(line: string, oneBasedColumn: number): number {
  return Array.from(line).slice(0, Math.max(0, oneBasedColumn - 1)).join('').length;
}
export function diagnosticMessage(d: MintDiagnostic): string {
  const lines = [d.message + (d.generated ? ' (generated code)' : '')];
  if (d.fix) lines.push(`Fix: ${d.fix}`);
  for (const related of d.related ?? []) lines.push(`Related: ${related}`);
  return lines.join('\n');
}
