# Examples

Seven projects in the repository's `examples/` directory. Each page shows real excerpts: the gate fails when a block here no longer equals the file it names.

| Example | What it shows | Plugins | Run in Studio by the owner |
|---|---|---|---|
| [basic](./basic) | a shared class used by a server class and a client class | none | no |
| [shop](./shop) | remotes in both directions, with an enum and structs as parameters | replication | yes |
| [combat](./combat) | pooling, tags, reactive fields, signals, `match`, input, a replicated class | input, replication | yes |
| [arena](./arena) | a small complete game: Systems, replication, bound views, components | input, replication | yes, as probes; not as a played game |
| [explain](./explain) | what a debug build reports when a handler fails | none | yes, server only |
| [replication-measure](./replication-measure) | a harness that measures replication traffic | replication | no |
| [plugin](./plugin) | a project plugin of your own: one annotation, two hooks, one provided module | audit (the plugin is in the example) | no |

To build any of them from a clone of the repository:

```sh
mint build examples/combat
mint check examples/combat
rojo build examples/combat/default.project.json -o combat.rbxlx
```

The examples' `mint.config` files point at the repository's own copies of luau-lsp and the Roblox definitions (`../../tools/luau-lsp`). When you copy an example elsewhere, change `analyzer` and `definitions`, or delete the two lines and put `luau-lsp` on your `PATH`.

"Run in Studio" means a recorded session of the project's owner; the [verification status](../project/verification) says which, and what was not run.
