# Docs site: steps for the owner

The site (`site/`) builds and passes its checks in the gate. Each step is the owner's; none of them blocks work on the repository.

State as of 2026-11-30, from the owner's statements (the agent did not see the GitHub settings pages; the API reports the repository `I3yne/Mint` as public): the repository is public and owned by a user account; GitHub Pages' source is **GitHub Actions**; the variable `MINT_PAGES` is set to `enabled`; the workflow "Deploy docs site" ran; the site opens at <https://i3yne.github.io/Mint/> (the owner opened it). Not reported by the owner: browser checks of dark mode, the mobile layout, search (English and Thai), the copy buttons, the Thai half of the site, and a custom domain. The file was first written when the repository was private; the sections below were updated on 2026-11-30 to record what the owner did, and everything nobody reports stays unticked.

## 1. GitHub Actions (was blocked by billing; now running)

The first CI run on this repository (on push, while it was still private) was blocked by GitHub with this annotation:

> The job was not started because recent account payments have failed or your spending limit needs to be increased. Please check the 'Billing & plans' section in your settings

After the repository became public, a Deploy docs site run succeeded. The owner re-ran CI; its result: **Run CI (46301149604) completed with `success`** (reported by the owner; the jobs were not listed one by one, and how the billing block was resolved is not reported). Kept for the record; nothing to do here unless the jobs stop starting again.

## 2. Deploy to GitHub Pages

- [x] Decide the visibility. GitHub Pages for a private repository needs a paid plan; on the free plan the repository must be public. A public repository also makes the site's "Edit this page" links work for readers. **The repository is public** (the owner's decision; a public repository also makes the "Edit this page" links work).
- [x] Settings > Pages > Build and deployment > Source: **GitHub Actions**. (The owner set it.)
- [x] Settings > Secrets and variables > Actions > Variables: add `MINT_PAGES` with the value `enabled`. (The owner set it.)
- [x] Merge the pull request, or run the workflow "Deploy docs site" by hand (Actions > Deploy docs site > Run workflow). (The workflow ran and the site opens; how it was triggered is not reported.)
- [x] Open `https://i3yne.github.io/Mint/` and `https://i3yne.github.io/Mint/th/`. (The owner opened the root and reports that the site opens; the Thai half was not reported.)

In fish, with `gh` (kept for the next repository):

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
- [ ] The copy buttons of the code blocks. (Not reported by the owner.)

## 4. The first-run page's last step

- [ ] Follow `start/first-project` to the end and open `my-game.rbxlx` in Roblox Studio. The Output should show `Hello, Mint!` and `Welcome, <name> you are visitor 1`. The gate replays every step before this one; this one has never been run.

## 5. Review the Thai pages

Every Thai page was written by the agent. **The owner has read every Thai page of the site and found nothing to change** (the owner's statement). 42 of the 43 translated pages carry `reviewed: true`; `th/guide/editor.md` was changed by the agent afterwards (the install commands no longer flip the grammar; the repository is public), so it is `reviewed: false` again until the owner re-reads that one page. The reference pages stay English in both locales by decision, and `reference/language` stays untranslated (its pages keep the notice).

- [x] `python3 scripts/site_i18n.py --review` writes the list `docs/SITE_THAI_REVIEW.md`: every Thai page, its English source, its state. (Regenerated on 2026-11-30 by this round; it shows every translated page reviewed, except `th/guide/editor.md`, which is not reviewed.)
- [x] Per page: read it next to the English page, correct it, set `reviewed: true` in its front matter. The notice on that page disappears. `python3 scripts/site_i18n.py --check` must still pass (code blocks, anchors and numbers equal to the English page; glossary terms). (Done: the owner read every Thai page and found nothing to change; `reviewed: true` was set on every translated page by this round. One page, `th/guide/editor.md`, was edited by the agent afterwards, so it is `reviewed: false` again; `--check` reports 1 unreviewed.)
- [ ] `site/glossary.json` decides which terms stay English. If a choice reads badly, change the glossary first and the pages after it.
- [ ] `reference/language` is not translated; decide whether it should be.

## 6. Optional

- [x] The two spellings of the owner's name: URLs use `I3yne`, `LICENSE` and `README.md` say `I3nyx`. The site copies each from its source. **Decided by the owner (D178):** the copyright holder is I3nyx; URLs keep the account `git remote` reports; nothing is changed.
- [x] `README.md` links to the site with the address above; correct it if the address differs. (The address is the one in use; the README links the live site.)
- [ ] A custom domain. (Not reported; if wanted: DNS at the registrar, a `CNAME` file in `site/pages/public/`, `base` in `site/.vitepress/config.mts` and `BASE` in `scripts/site_check.py`.)
