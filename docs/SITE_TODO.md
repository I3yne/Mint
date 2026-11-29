# Docs site: steps for the owner

The site (`site/`) builds and passes its checks in the gate. **Nothing below has been run.** Each step is the owner's; none of them blocks work on the repository.

State when this file was written: the repository is private and owned by a user account, GitHub Pages is not enabled, and the variable `MINT_PAGES` is not set, so the deployment workflow skips its jobs.

## 1. Before anything else: GitHub Actions does not start jobs

Every job of the pull request's CI run ended after two seconds with this annotation from GitHub:

> The job was not started because recent account payments have failed or your spending limit needs to be increased. Please check the 'Billing & plans' section in your settings

- [ ] Fix it under GitHub > Settings > Billing and plans (a failed payment, or the spending limit for Actions).
- [ ] Re-run the checks of the pull request: `gh pr checks <number>` must show the jobs `Rust (ubuntu-latest)`, `Rust (windows-latest)`, `Catalog and extension`, `Zed extension` and `Docs site` passing.

Until then **the CI job "Docs site" has never run on GitHub**. What stands in for it: the same script, `scripts/check-site.sh`, run locally in a fresh clone without Rojo, luau-lsp and Lune on the `PATH` (the result is in `docs/PROGRESS.md`, "DS M7 and M8 note").

## 2. Deploy to GitHub Pages

- [ ] Decide the visibility. GitHub Pages for a private repository needs a paid plan; on the free plan the repository must be public. A public repository also makes the site's "Edit this page" links work for readers.
- [ ] Settings > Pages > Build and deployment > Source: **GitHub Actions**.
- [ ] Settings > Secrets and variables > Actions > Variables: add `MINT_PAGES` with the value `enabled`.
- [ ] Merge the pull request, or run the workflow "Deploy docs site" by hand (Actions > Deploy docs site > Run workflow).
- [ ] Open `https://i3yne.github.io/Mint-Extension/` and `https://i3yne.github.io/Mint-Extension/th/`.

In fish, with `gh`:

```fish
gh variable set MINT_PAGES --body enabled
gh workflow run "Deploy docs site"
gh run list --workflow "Deploy docs site" --limit 1
```

If the repository is renamed or gets a custom domain, change `base` in `site/.vitepress/config.mts` (and `BASE` in `scripts/site_check.py`); a custom domain also needs a `CNAME` file in `site/pages/public/`.

## 3. Look at the deployed site (never done by anyone)

- [ ] The home page, one guide, one generated reference page, in light and in dark mode, on a desktop and on a phone. The gate checks the viewport tag and the theme's colour tokens in the built HTML; nobody has looked at a rendered page.
- [ ] The language switch on a translated page, on a reference page and on `reference/language` (the one prose page without a Thai version).
- [ ] A link with an anchor from a Thai page, for example the `MINT0601` link in the Thai Systems guide.
- [ ] Search in English and in Thai (for example `replicate`, then `คอมไพล์`). The Thai tokenizer uses `Intl.Segmenter`; it was tried in Node, never in a browser.
- [ ] A wrong address under `/th/`: the 404 page should be in Thai.
- [ ] Syntax colours of a `mint` block and of a `luau` block.

## 4. The first-run page's last step

- [ ] Follow `start/first-project` to the end and open `my-game.rbxlx` in Roblox Studio. The Output should show `Hello, Mint!` and `Welcome, <name> you are visitor 1`. The gate replays every step before this one; this one has never been run.

## 5. Review the Thai pages

Every Thai page was written by the agent and carries the notice "machine-assisted translation, not yet reviewed". No Thai speaker has read any of them.

- [ ] `python3 scripts/site_i18n.py --review` writes the list `docs/SITE_THAI_REVIEW.md`: every Thai page, its English source, its state.
- [ ] Per page: read it next to the English page, correct it, set `reviewed: true` in its front matter. The notice on that page disappears. `python3 scripts/site_i18n.py --check` must still pass (code blocks, anchors and numbers equal to the English page; glossary terms).
- [ ] `site/glossary.json` decides which terms stay English. If a choice reads badly, change the glossary first and the pages after it.
- [ ] `reference/language` is not translated; decide whether it should be.

## 6. Optional

- [x] The two spellings of the owner's name: URLs use `I3yne`, `LICENSE` and `README.md` say `I3nyx`. The site copies each from its source. **Decided by the owner (D178):** the copyright holder is I3nyx; URLs keep the account `git remote` reports; nothing is changed.
- [ ] `README.md` links to the site with the address above; correct it if the address differs.
