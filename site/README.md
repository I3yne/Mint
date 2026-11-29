# The Mint documentation site

A [VitePress](https://vitepress.dev) project. English is the source language (the root locale); Thai (`th/`) is a translation. The site is deployed to GitHub Pages by `.github/workflows/site.yml`; what the owner has to switch on first is in `docs/SITE_TODO.md`.

Internal documents (`docs/`: plans, PROGRESS, DECISIONS) are not part of the site and are never published by it.

## Commands

```sh
cd site
npm ci                 # installs VitePress 1.6.4, the only dependency, from the lockfile
npm run dev            # a local server with live reload
npm run build          # writes site/.vitepress/dist
npm run preview        # serves the built site
```

Node 20 or newer (VitePress needs 18 or newer; CI uses 22).

The checks, from the repository root (they need a built compiler: `cargo build -p mint-cli`):

```sh
bash scripts/check-site.sh                      # everything below, then the build and the built-HTML checks
python3 scripts/site_gen.py --check             # generated reference pages are current
python3 scripts/site_snippets.py --check        # every code block compiles or matches its source
python3 scripts/site_firstrun.py                # replays "Your first project" in an empty directory and compares
python3 scripts/site_i18n.py --check            # the rules of the Thai locale
python3 scripts/site_check.py --sources --built # links, anchors, leftovers, overclaims, sizes
python3 scripts/site_selftest.py                # every check fails on a deliberate mutation (-k <text> for a subset)
```

`scripts/check-all.sh` runs `scripts/check-site.sh`; so does the "Docs site" job of CI, which also keeps the built site as an artifact of every pull request.

## Layout

| Path | What it is |
|---|---|
| `pages/` | the English pages (the VitePress source directory) |
| `pages/th/` | the Thai locale: the same tree, file for file |
| `pages/public/` | files copied as they are (the favicon) |
| `nav.json` | the site map: navigation bar and sidebar, written once in English |
| `glossary.json` | how Thai pages render technical terms, and every Thai navigation label |
| `data/` | hand-written text that generators merge with facts read from the code |
| `.vitepress/config.mts` | the configuration: `base`, locales, search, the `.mint` grammar |
| `.vitepress/theme/` | the default theme plus the translation banners and a few colours |

## Writing a page

1. Add `pages/<section>/<name>.md` and an entry in `nav.json` (and its Thai label under `navLabels` in `glossary.json`).
2. Link to other pages relatively (`./other`, `../reference/errors`), never from the root. The Thai tree mirrors the English one, so the same link works in both.
3. Every `mint` and `luau` code block says on its fence how it is checked. The list is at the top of `scripts/site_snippets.py`; the common ones:

   ````md
   ```mint check id=counter        <- a whole file; must compile without warnings
   ```mint fragment=body           <- statements; compiled inside a class and a func
   ```mint error=MINT0102          <- must fail with exactly this code
   ```luau generated=counter       <- left empty; filled with the compiler's output
   ```text diagnostic=bad          <- left empty; filled with what the compiler printed
   ```mint file=examples/basic/src/common/Score.mint lines=1-9
   ````

4. `python3 scripts/site_snippets.py --write` fills the generated blocks and excerpts. Never type generated Luau by hand.
5. `python3 scripts/site_i18n.py --write` creates the Thai stub (the English page with a "not translated" notice).

Pages with `generatedBy` in their front matter are written by `scripts/site_gen.py`; edit the generator or its source, not the page.

## Translating a page into Thai

1. Replace the stub `pages/th/<same path>` with the translation. Front matter:

   ```yaml
   ---
   translationOf: guide/classes.md
   sourceHash: 0000000000000000
   reviewed: false
   ---
   ```

2. Keep every code block where it is, with the same fence line. Do not translate code, identifiers, commands, file names, error codes or the text of compiler and runtime messages. `python3 scripts/site_i18n.py --write` copies the code blocks from the English page, so they need not be typed.
3. Follow `glossary.json`: terms with policy `keep` stay English.
4. Keep the headings in the order and at the levels of the English page. `python3 scripts/site_i18n.py --write` appends `{#anchor}` with the English id to each heading, so a link `page#anchor` leads to the same place in both languages.
5. Write numbers, dates and versions as the English page has them (`209 ns`, `2026-11-28`, `0.745.0.7451137`). The check compares the digits of the two pages.
6. `python3 scripts/site_i18n.py --stamp th/guide/classes.md` records the hash of the English text the translation was made from.

The banners are drawn by the theme, never written in a page: "not yet reviewed" while `reviewed: false`, "may be out of date" when the English page changed after the stamp, "not translated" on a stub. The owner sets `reviewed: true` after reading a page; `python3 scripts/site_i18n.py --review` writes the list of pages to review to `docs/SITE_THAI_REVIEW.md`.

`pages/th/project/verification.md` is the one Thai page that a generator writes (`generated: labels`): `scripts/site_gen.py` puts Thai headings and state words around the notes of `data/verification.json`. Change the labels in `VERIFICATION_LABELS` in that script, not in the page.

What the owner has to do by hand (enable Pages, look at the deployed site, review the Thai pages) is in `docs/SITE_TODO.md`.
