# Contributing

Mint is a personal project, published as it is.

- **No support is promised.** Questions may go unanswered.
- **Issues and pull requests may be ignored**, including good ones. This is not a judgement of them.
- **Nothing is stable.** The language, the generated code, the wire format of replication and the command line can change in any commit. There are no releases.

If that suits you, you are welcome to read, fork and use the code under its [license](./license).

## If you report a problem anyway

A report that can be acted on has:

- the output of `mint --version` and `mint doctor`;
- the smallest `.mint` file that shows the problem;
- what you expected and what happened, with the full text of the diagnostic;
- for a problem in Studio: whether it is a debug or a release build, and the Output text.

## If you change the code

The repository has one check that must pass, and it is the same one the project's own work is held to:

```sh
bash scripts/setup-tools.sh    # once: the pinned tools
bash scripts/check-all.sh      # the whole gate
```

The gate builds the compiler, runs its tests, compiles and type-checks every example, runs the runtime in Lune, checks the editor grammar, and builds this site with all of its checks. It takes a long time on a small machine (about 35 minutes on two cores).

Rules the project keeps for itself, which a change should keep too:

- **A diagnostic says how sure it is.** A fix is offered only when the cause is certain; otherwise possible causes are listed.
- **Nothing is called verified without a record.** A Studio result is a session someone ran and wrote down.
- **Vendored code stays unmodified.**
- **Generated files are generated.** The error catalog, the lint list and the reference pages of this site come from data files; change the data and run the generator.

## This site

The pages are Markdown in `site/pages/`. `site/README.md` explains the checks: every code block is compiled or taken from a real file, the reference pages are generated, and the Thai pages are tied to their English sources by a hash. `bash scripts/check-site.sh` runs all of it.
