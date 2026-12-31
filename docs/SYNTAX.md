# Per-project syntax (`mint.toml`)

A project can rename Mint's own keywords and use `{ ... }` blocks for Mint
declarations by adding `mint.toml` next to `mint.config`. Luau syntax is never
renamed: `local`, `if`, `then`, `end`, `function`, `for`, `while`, `repeat`,
`return`, `type`, `export`, `const`, and every other Luau keyword keep their
meaning.

`mint.toml` is read only from the project root, the same directory as
`mint.config`. Other projects, packages and libraries use their own root (and
their own `mint.toml`, if any); a project without `mint.toml` behaves exactly
as before.

## Format

```toml
[syntax]
# "end" (default) or "braces"
blocks = "braces"

[syntax.keywords]
# canonical Mint keyword = "replacement"
var = "field"
func = "fn"
className = "kind"
extends = "inherits"
signal = "event"
private = "hidden"
static = "shared"
enum = "choices"
struct = "shape"
interface = "contract"
```

`[syntax]` and `[syntax.keywords]` are the only tables. Values are quoted
strings; comments start with `#`. An unknown table, unknown key, duplicate
key, or non-identifier replacement is reported as `MINT0001` at its line in
`mint.toml`.

Renamable keywords are Mint's contextual keywords:

- Headers: `extends`, `className`, `name`, `tags`, `dynamic`, `tracked`,
  `pooled`, `service`, `package`, `use`, `implements`
- Declarations and modifiers: `var`, `func`, `private`, `static`, `override`,
  `reactive`, `signal`, `on`, `enum`, `struct`, `interface`, `has`,
  `delegates`, `requires`
- Bodies and patterns: `is`, `match`, `case`, `replicate`
- Handler order: `before`, `after`, `priority`
- Built-in annotations: `server`, `client`, `ready`

Annotations are written with the same `@` prefix: with `server = "srv"`, the
annotation is `@srv`. The canonical spelling of a renamed keyword is no
longer needed at those positions, but remains usable as an ordinary
identifier in Luau bodies. Replacement names may not be:

- a Luau keyword or reserved word (`local`, `end`, `function`, `type`,
  `export`, `const`, ...),
- another Mint keyword that was not itself renamed,
- the same replacement as another keyword.

Each of these is a located error in `mint.toml` (`MINT0001`).

## Braces blocks

With `blocks = "braces"`, Mint blocks use `{` on the header line and `}` on
their own line:

```mint
kind Hero {
field hp: number = 1
fn Heal(amount: number) {
    hp += amount
}
}

choices State {
Idle
Run
}
```

This applies to classes (`{` after a header line, `}` after the last member),
`func`, `on`, `match`, `enum`, `struct`, and `interface`. Blocks must span
lines: an opening `{` and its closing `}` cannot share the header line, so
every edit keeps the source's line count.

Luau inside a Mint body is unchanged:

```mint
fn Check(value: number): number {
    if value > 0 then
        return value
    end
    local t = { a = 1, b = 2 }
    return t.a
}
```

The Luau `if ... end`, `function ... end`, `for ... end`, `while ... end`,
`repeat ... until ...` and table `{ ... }` stay as written. Mint's own `{ ... }`
is translated to canonical Mint before the existing compiler and language
server run.

A missing `{`, a stray `end` in braces mode, a same-line block, or an
unclosed Mint block is reported as `MINT0101` on the original `.mint` line.

## Line numbers and diagnostics

Every translation replaces text on the line where it was written; no line is
added or removed. Generated Luau therefore keeps the same line numbers as the
source, and diagnostics point at the author's lines and columns (for example
the `hp` in `field hp` is reported at its original column, not shifted by the
longer replacement).

## Compiler and language server

- `mint build`, `mint check`, `mint map`, the session/debug APIs and the
  incremental cache use the project's `mint.toml`. Changing it invalidates the
  session memo and build cache because the syntax configuration is part of the
  configuration key.
- `mint lsp` reads the `mint.toml` of each open file's project. Diagnostics,
  completion (renamed keywords and annotations are offered under their new
  names), document symbols, formatting, go-to-definition, references, rename,
  hover and semantic tokens work on the editor's own syntax while the compiler
  analysis runs on canonical Mint. Formatting keeps the project's keywords and
  braces and changes whitespace only.
- Invalid `mint.toml` is reported by both `mint build`/`mint check` and
  `mint lsp` as a `MINT0001` diagnostic on `mint.toml`.
