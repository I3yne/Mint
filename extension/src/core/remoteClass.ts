import type { MintSchema } from './schema';

/**
 * Choosing which class a `ClassName.` completion is asking about.
 *
 * BUG K: typing `Shop.` inside `Hud.mint` offered `Announce`, `AnnounceExcept`
 * and `ShowMessage` — Hud's own remotes — instead of Shop's. The provider
 * looked up the current file's schema and nothing else, so the identifier
 * before the dot was parsed and then ignored. It only looked right in the
 * cases it was written against: a file whose opposite-side neighbour happened
 * to be the file's own class, which is never.
 *
 * This module is pure so the Windows path handling can be tested without an
 * editor. Everything here is about matching a *typed name* to *some other
 * file's schema*, which is where the bug lived.
 */

/** A schema plus the absolute path it was loaded from. */
export interface IndexedSchema {
  /** Absolute path of the `.mint` file. Compared with `path.resolve`, never by string. */
  fsPath: string;
  schema: MintSchema;
}

export interface Resolution {
  /** The name the user typed before the dot. */
  className: string;
  /** The schema for that class, or undefined when the project has none. */
  schema?: MintSchema;
  /** How it was found, for the output channel. */
  via: 'current' | 'index' | 'underscore' | 'none';
  /** Every indexed class name, so a miss can be reported usefully. */
  known: string[];
}

/**
 * Normalise a path for comparison: absolute, forward slashes, lower case.
 *
 * `mint schema` reports `file` as the compiler saw it, which on Windows is
 * `.\examples\shop\src\server\Shop.mint` — a relative path with a backslash
 * separator and a drive-relative prefix. A URI gives `/c:/…` in some
 * spellings. Comparing those as strings never matches, and comparing
 * case-sensitively fails when the drive letter or a directory differs in case,
 * which Windows treats as the same file. So: resolve, unify separators, fold
 * case. This deliberately over-matches on case-sensitive filesystems, where
 * the cost is picking a schema for a file whose name differs only in case, and
 * the alternative is a miss on every Windows project.
 */
export function normalisePath(file: string, root?: string): string {
  // Deliberately *not* `node:path`. The extension runs on the user's platform,
  // but the tests run on Linux and must still see Windows spellings normalised
  // the way Windows would. Using `path.resolve` made a Linux test resolve
  // `C:\\proj` as a relative name and prefix the working directory, which is a
  // portability bug in the normaliser itself, not only in the test: a remote
  // window (WSL, SSH) sees Windows paths from a Linux process.
  let value = file.trim();
  // A Windows verbatim path (`\\?\C:\...`) is the *same file* as `C:\...`, and
  // `fs.realpathSync` returns that spelling on Windows. Left alone it normalises
  // to `//?/c:/...`, which matches no other spelling of the same file -- so a
  // diagnostic's path and a workspace file's path would never compare equal.
  // `\\?\UNC\srv\share\x` is the verbatim spelling of `\\srv\share\x`.
  if (value.startsWith('\\\\?\\UNC\\')) value = '\\\\' + value.slice(8);
  else if (value.startsWith('\\\\?\\')) value = value.slice(4);
  // A Windows drive letter makes the path absolute no matter what the host is.
  const drive = /^([A-Za-z]):([\\/]|$)/.exec(value);
  const unc = value.startsWith('\\\\');
  const posix = value.startsWith('/');
  if (!drive && !unc && !posix && root) {
    // Relative to the project root, which is the form `mint schema` reports.
    value = `${root.replace(/[\\/]+$/, '')}/${value}`;
  }
  const unified = value.replace(/\\/g, '/');
  const prefix = drive ? `${drive[1].toLowerCase()}:/` : unc ? '//' : unified.startsWith('/') ? '/' : '';
  const rest = (drive ? unified.slice(2) : unified).replace(/^\/+/, '');
  // Collapse `.` and `..` textually; `..` above the root is clamped, which is
  // what the filesystem does for an absolute path.
  const parts: string[] = [];
  for (const segment of rest.split('/')) {
    if (!segment || segment === '.') continue;
    if (segment === '..') { parts.pop(); continue; }
    parts.push(segment.toLowerCase());
  }
  return `${prefix}${parts.join('/')}`;
}

/** True when two spellings name the same file. */
export function sameFile(a: string, b: string, root?: string): boolean {
  return normalisePath(a, root) === normalisePath(b, root);
}

/**
 * Which side may reach a class's facade.
 *
 * A facade exists so the *opposite* side can call in: a `@server` class's
 * remotes are called from client files, a `@client` class's from server files,
 * and a `@shared` class exposes its remotes to both. Same-side files use the
 * class module directly, so its remotes are not facade members there. This is
 * deliberately *not* `visible()` from schema.ts: that answers "may this file
 * see that class for inheritance", where a client never sees a server class.
 * For a facade the answer is the opposite, which is why reusing it would hide
 * every remote of the class the user is asking about.
 */
export function facadeVisible(from: MintSchema['side'], target: MintSchema['side']): boolean {
  if (target === 'shared') return from !== 'shared';
  return from !== target;
}

/**
 * The direction a remote must have to be callable from `from` through a facade.
 *
 * A facade stub for a server-to-client remote fires at the server; for a
 * client-to-server remote it fires at the server too, from the client. So the
 * *caller* is whichever side is opposite the declaring class: a client file
 * calling `Shop.Buy` reaches a client-to-server stub, and a server file calling
 * `Hud.Announce` reaches a server-to-client stub. Filtering by the class's own
 * side would therefore select the one direction the caller cannot invoke.
 */
export function callableDirection(from: MintSchema['side']): 'clientToServer' | 'serverToClient' | undefined {
  if (from === 'client') return 'clientToServer';
  if (from === 'server') return 'serverToClient';
  return undefined;
}

/**
 * Pick the class schema a `ClassName.` completion is about.
 *
 * Order matters and each step is a distinct bug shape:
 *
 * 1. The name equals this file's class and this file has remotes: it is the
 *    class module, not a facade. Return it so the caller can decline (members
 *    come from the ordinary schema path).
 * 2. A class of that name exists in the project and this file may call it
 *    through a facade. This is the case BUG K broke.
 * 3. No class of that name: an underscore prefix is how Luau names an unused
 *    local for a facade (`local _Shop = require(...)`), so retry without it.
 *    Only *then* give up, and report the names that do exist.
 */
export function resolveRemoteClass(
  className: string, own: MintSchema, index: IndexedSchema[], root?: string,
): Resolution {
  const known = [...new Set(index.map(entry => entry.schema.className).filter((name): name is string => !!name))].sort();
  // The name is this file's own class. That is never a facade reference: the
  // class module is what is in scope, and its members come from the ordinary
  // schema path. Answering `current` here (rather than falling through to the
  // index, where a same-side class is not facade-visible) is what turns the
  // case into an explanation in the log instead of "no class".
  if (own.className && className === own.className) {
    return {className, schema: own, via: 'current', known};
  }
  // A class of that name that this file can reach through its facade. Same-side
  // classes are excluded: those files use the class module.
  const usable = index.filter(entry => entry.schema.className === className && facadeVisible(own.side, entry.schema.side));
  if (usable.length) {
    // Two projects in one workspace can define the same class name. Prefer the
    // one in this file's project, then the one that actually has remotes, so a
    // stale duplicate cannot shadow the real class.
    const inRoot = (entry: IndexedSchema): number => (root && sameRootPath(entry.fsPath, root) ? 0 : 1);
    const hasRemotes = (entry: IndexedSchema): number => (entry.schema.methods.some(method => !!method.remote) ? 0 : 1);
    const ranked = [...usable].sort((a, b) => inRoot(a) - inRoot(b) || hasRemotes(a) - hasRemotes(b));
    return {className, schema: ranked[0].schema, via: 'index', known};
  }
  if (className.startsWith('_')) {
    const bare = className.replace(/^_+/, '');
    const withoutPrefix = resolveRemoteClass(bare, own, index, root);
    if (withoutPrefix.schema) return {...withoutPrefix, className, via: 'underscore'};
  }
  return {className, via: 'none', known};
}

/** Same project, compared the way Windows would compare it. */
function sameRootPath(file: string, root: string): boolean {
  return normalisePath(file, root).startsWith(normalisePath(root).replace(/\/?$/, '/'));
}

/**
 * The remotes of `schema` a file on `from` can actually call, newest first by
 * declaration order.
 *
 * Only `@remote` members survive: a facade's exported type contains nothing
 * else, so anything else would be code the analyzer rejects. The direction
 * filter then drops remotes pointing the wrong way — those are invoked on the
 * *declaring* side, so they are not members this file can call.
 */
export function callableRemotes(schema: MintSchema, from: MintSchema['side']): MintSchema['methods'] {
  const direction = callableDirection(from);
  return schema.methods.filter(method => {
    if (!method.remote) return false;
    // `from === 'shared'` has no facade to call through; `callableDirection`
    // reports undefined and every remote is shown, which is what a shared
    // module sees: the facade exports all of them.
    if (!direction) return true;
    return method.remote.direction === direction;
  });
}
