import { spawn, type ChildProcessWithoutNullStreams } from 'node:child_process';

/** One JSON-RPC message as LSP frames carry it. */
export type LspMessage = Record<string, unknown>;

/**
 * Split the byte stream from a language server into JSON-RPC messages.
 * Each frame is `Content-Length: N\r\n\r\n` followed by N UTF-8 bytes.
 */
export class FrameParser {
  private buffer: Buffer = Buffer.alloc(0);

  push(chunk: Buffer): LspMessage[] {
    this.buffer = Buffer.concat([this.buffer, chunk]);
    const messages: LspMessage[] = [];
    while (true) {
      const headerEnd = this.buffer.indexOf('\r\n\r\n');
      if (headerEnd < 0) break;
      const header = this.buffer.subarray(0, headerEnd).toString('ascii');
      const match = /Content-Length:\s*(\d+)/i.exec(header);
      const start = headerEnd + 4;
      if (!match) {
        this.buffer = this.buffer.subarray(start);
        continue;
      }
      const length = Number(match[1]);
      if (!Number.isFinite(length) || length < 0) {
        this.buffer = this.buffer.subarray(start);
        continue;
      }
      if (this.buffer.length < start + length) break;
      const body = this.buffer.subarray(start, start + length).toString('utf8');
      this.buffer = this.buffer.subarray(start + length);
      try {
        const value: unknown = JSON.parse(body);
        if (value && typeof value === 'object' && !Array.isArray(value)) messages.push(value as LspMessage);
      } catch {
        // A malformed frame is skipped; the next Content-Length starts a new one.
      }
    }
    return messages;
  }
}

/** Encode one JSON-RPC message with its `Content-Length` header. */
export function encodeMessage(message: unknown): Buffer {
  const body = Buffer.from(JSON.stringify(message), 'utf8');
  return Buffer.concat([Buffer.from(`Content-Length: ${body.length}\r\n\r\n`, 'ascii'), body]);
}

export interface LspClientOptions {
  cwd: string;
  env?: NodeJS.ProcessEnv;
  onNotification?: (method: string, params: Record<string, unknown>) => void;
  onLog?: (line: string) => void;
  onExit?: (code: number | null, signal: NodeJS.Signals | null) => void;
}

interface Waiting {
  resolve: (value: unknown) => void;
  reject: (error: Error) => void;
}

/**
 * A small LSP client over stdio: enough to start `mint lsp`, keep documents in
 * sync, and forward requests/responses. It does not depend on `vscode`, so the
 * same code runs in the extension and in the Node tests.
 */
export class LspClient {
  private child: ChildProcessWithoutNullStreams | undefined;
  private parser = new FrameParser();
  private nextId = 1;
  private pending = new Map<number, Waiting>();
  private stderr = '';
  private closing = false;

  constructor(
    private readonly command: string,
    private readonly args: string[],
    private readonly options: LspClientOptions,
  ) {}

  /** Spawn the server, send `initialize`, and wait for its capabilities. */
  async start(initializeParams: Record<string, unknown>): Promise<Record<string, unknown>> {
    const child = spawn(this.command, this.args, {
      cwd: this.options.cwd,
      env: this.options.env ?? process.env,
      stdio: ['pipe', 'pipe', 'pipe'],
      windowsHide: true,
    });
    this.child = child;
    child.stdout.on('data', (chunk: Buffer) => {
      for (const message of this.parser.push(chunk)) this.dispatch(message);
    });
    child.stderr.on('data', (chunk: Buffer) => {
      this.stderr += chunk.toString('utf8');
      const lines = this.stderr.split(/\r?\n/);
      this.stderr = lines.pop() ?? '';
      for (const line of lines) if (line.trim()) this.options.onLog?.(line);
    });
    child.on('error', (error) => {
      this.failAll(new Error(`${this.command}: ${error.message}`));
    });
    child.on('exit', (code, signal) => {
      this.failAll(new Error(`${this.command} exited (${code ?? signal ?? 'unknown'})`));
      this.options.onExit?.(code, signal);
    });
    const result = await this.request('initialize', initializeParams);
    this.notify('initialized', {});
    return (result ?? {}) as Record<string, unknown>;
  }

  /** Send a request and wait for the matching response. */
  request(method: string, params?: unknown): Promise<unknown> {
    const id = this.nextId++;
    const child = this.child;
    if (!child || child.exitCode !== null) {
      return Promise.reject(new Error(`${this.command} is not running`));
    }
    return new Promise<unknown>((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      this.write({ jsonrpc: '2.0', id, method, params: params ?? null });
    });
  }

  /** Send a notification (no answer). */
  notify(method: string, params?: unknown): void {
    if (!this.child || this.child.exitCode !== null) return;
    this.write({ jsonrpc: '2.0', method, params: params ?? null });
  }

  /** Ask the server to shut down, then close it. Safe to call more than once. */
  dispose(): void {
    if (this.closing) return;
    this.closing = true;
    const child = this.child;
    if (!child || child.exitCode !== null) {
      this.child = undefined;
      return;
    }
    const id = this.nextId++;
    this.write({ jsonrpc: '2.0', id, method: 'shutdown', params: null });
    this.notify('exit', null);
    const timer = setTimeout(() => {
      if (child.exitCode === null) child.kill();
    }, 300);
    timer.unref?.();
    child.once('exit', () => clearTimeout(timer));
  }

  private write(message: unknown): void {
    try {
      this.child?.stdin.write(encodeMessage(message));
    } catch {
      // The process is gone; the exit handler rejects what is waiting.
    }
  }

  private dispatch(message: LspMessage): void {
    const id = message.id;
    const method = message.method;
    if (typeof method === 'string') {
      this.answer(method, message.params, id);
      return;
    }
    if (typeof id === 'number') {
      const waiting = this.pending.get(id);
      if (!waiting) return;
      this.pending.delete(id);
      if (message.error) {
        const error = message.error as Record<string, unknown>;
        waiting.reject(new Error(typeof error.message === 'string' ? error.message : 'language server error'));
      } else {
        waiting.resolve(message.result);
      }
      return;
    }
    this.options.onNotification?.(String(method), (message.params ?? {}) as Record<string, unknown>);
  }

  private answer(method: string, params: unknown, id: unknown): void {
    if (typeof id !== 'number') {
      this.options.onNotification?.(method, (params ?? {}) as Record<string, unknown>);
      return;
    }
    // Server-to-client requests: answer what the server asks for, or null.
    if (method === 'workspace/configuration') {
      const items = (params as { items?: unknown[] } | undefined)?.items ?? [];
      this.write({ jsonrpc: '2.0', id, result: items.map(() => ({})) });
      return;
    }
    if (method === 'workspace/applyEdit') {
      this.write({ jsonrpc: '2.0', id, result: { applied: false } });
      return;
    }
    if (method === 'client/registerCapability' || method === 'client/unregisterCapability') {
      this.write({ jsonrpc: '2.0', id, result: null });
      return;
    }
    this.write({ jsonrpc: '2.0', id, result: null });
  }

  private failAll(error: Error): void {
    for (const waiting of this.pending.values()) waiting.reject(error);
    this.pending.clear();
  }
}
