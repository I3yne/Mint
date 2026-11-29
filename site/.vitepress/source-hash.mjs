// The hash a Thai page stores of the English page it was translated from
// (`sourceHash` in its front matter). The bodies of fenced code blocks are left
// out: code is compared block by block by `scripts/site_i18n.py`, and a change
// to compiler output must not mark a translation as out of date.
// The same function is `source_hash` in `scripts/site_i18n.py`; that script's
// `--check` runs this file and compares the two on every English page.
import { createHash } from 'node:crypto'
import { readFileSync } from 'node:fs'
import { pathToFileURL } from 'node:url'

export function proseOf(text) {
  const kept = []
  let fence = null
  for (const line of text.replace(/\r\n/g, '\n').split('\n')) {
    const stripped = line.trim()
    if (fence === null) {
      const open = /^(`{3,}|~{3,})/.exec(stripped)
      if (open) fence = open[1]
      kept.push(line)
    } else if (stripped.startsWith(fence) && new Set(stripped).size === 1) {
      fence = null
      kept.push(line)
    }
  }
  return kept.join('\n')
}

export function sourceHash(text) {
  return createHash('sha256').update(proseOf(text), 'utf8').digest('hex').slice(0, 16)
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  for (const file of process.argv.slice(2)) {
    console.log(`${sourceHash(readFileSync(file, 'utf8'))} ${file}`)
  }
}
