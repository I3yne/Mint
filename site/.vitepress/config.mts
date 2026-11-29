// The Mint documentation site. Facts about VitePress used here come from its
// documentation at tag v1.6.4 (docs/PROGRESS.md, "DS M0 spike note").
import { existsSync, readFileSync } from 'node:fs'
import { dirname, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { defineConfig, type DefaultTheme } from 'vitepress'
import luau from 'shiki/langs/luau.mjs'
import { sourceHash } from './source-hash.mjs'

const here = dirname(fileURLToPath(import.meta.url))
const site = resolve(here, '..')
const repo = resolve(site, '..')
const pages = resolve(site, 'pages')
const json = (path: string) => JSON.parse(readFileSync(path, 'utf8'))

// Owner and repository as `git remote -v` prints them (I3yne/Mint-Extension).
const repository = 'https://github.com/I3yne/Mint-Extension'
const base = '/Mint-Extension/'

// One grammar: the TextMate grammar of the VS Code extension, generated from
// data/keywords.json and checked by scripts/gen-extension-grammar.py.
const mintGrammar = json(resolve(repo, 'extension/syntaxes/mint.tmLanguage.json'))

// The site map (site/nav.json) is written once, in English. Thai labels come
// from site/glossary.json ("navLabels"); a label without one stops the build.
interface Entry { text: string; link?: string; items?: Entry[]; collapsed?: boolean }
const map: { nav: Entry[]; sidebar: Entry[] } = json(resolve(site, 'nav.json'))
const glossary = json(resolve(site, 'glossary.json'))

function label(text: string, locale: 'en' | 'th'): string {
  if (locale === 'en') return text
  const thai = glossary.navLabels[text]
  if (typeof thai !== 'string' || !thai) {
    throw new Error(`site/glossary.json: navLabels has no Thai label for "${text}"`)
  }
  return thai
}

function localized(entries: Entry[], locale: 'en' | 'th'): any[] {
  const prefix = locale === 'th' ? '/th' : ''
  return entries.map((entry) => ({
    text: label(entry.text, locale),
    ...(entry.link ? { link: prefix + entry.link } : {}),
    ...(entry.collapsed !== undefined ? { collapsed: entry.collapsed } : {}),
    ...(entry.items ? { items: localized(entry.items, locale) } : {})
  }))
}

// Thai has no spaces between words. Without this a Thai sentence is one search
// token and only whole phrases match (measured in the M0 spike).
function tokenize(text: string): string[] {
  const out: string[] = []
  const thai = typeof Intl !== 'undefined' && 'Segmenter' in Intl
    ? new Intl.Segmenter('th', { granularity: 'word' })
    : null
  for (const part of text.split(/[\n\r\p{Z}\p{P}]+/u)) {
    if (!part) continue
    if (thai && /[\u0E00-\u0E7F]/.test(part)) {
      for (const piece of thai.segment(part)) if (piece.isWordLike) out.push(piece.segment)
    } else {
      out.push(part)
    }
  }
  return out
}

const english: DefaultTheme.Config = {
  nav: localized(map.nav, 'en'),
  sidebar: localized(map.sidebar, 'en'),
  editLink: { pattern: `${repository}/edit/main/site/pages/:path`, text: 'Edit this page on GitHub' },
  footer: {
    message: 'MIT License. A personal project, published as-is: no support or stability is promised.',
    copyright: 'Mint is not affiliated with Roblox Corporation.'
  }
}

const thai: DefaultTheme.Config = {
  nav: localized(map.nav, 'th'),
  sidebar: localized(map.sidebar, 'th'),
  editLink: { pattern: `${repository}/edit/main/site/pages/:path`, text: 'แก้ไขหน้านี้บน GitHub' },
  footer: {
    message: 'สัญญาอนุญาต MIT โปรเจกต์ส่วนตัว เผยแพร่ตามสภาพ ไม่รับประกันการสนับสนุนหรือความเสถียร',
    copyright: 'Mint ไม่มีส่วนเกี่ยวข้องกับ Roblox Corporation'
  },
  outline: { label: 'ในหน้านี้', level: [2, 3] },
  docFooter: { prev: 'หน้าก่อนหน้า', next: 'หน้าถัดไป' },
  lastUpdated: { text: 'แก้ไขล่าสุด' },
  darkModeSwitchLabel: 'ธีม',
  lightModeSwitchTitle: 'เปลี่ยนเป็นธีมสว่าง',
  darkModeSwitchTitle: 'เปลี่ยนเป็นธีมมืด',
  sidebarMenuLabel: 'เมนู',
  returnToTopLabel: 'กลับขึ้นด้านบน',
  langMenuLabel: 'เปลี่ยนภาษา',
  skipToContentLabel: 'ข้ามไปยังเนื้อหา',
  notFound: {
    title: 'ไม่พบหน้านี้',
    quote: 'ลิงก์อาจเก่าหรือพิมพ์ผิด ลองเริ่มจากหน้าแรก',
    linkLabel: 'ไปหน้าแรก',
    linkText: 'กลับหน้าแรก'
  }
}

export default defineConfig({
  srcDir: 'pages',
  base,
  cleanUrls: true,
  lastUpdated: true,
  title: 'Mint',
  description: 'Mint compiles .mint files (Luau plus classes, lifecycle, signals and typed remotes) to readable Luau for Roblox.',
  head: [['link', { rel: 'icon', type: 'image/svg+xml', href: `${base}favicon.svg` }]],

  locales: {
    root: { label: 'English', lang: 'en', themeConfig: english },
    th: {
      label: 'ภาษาไทย',
      lang: 'th',
      link: '/th/',
      description: 'Mint คอมไพล์ไฟล์ .mint (Luau ที่เพิ่ม class, lifecycle, signal และ remote แบบมี type) เป็น Luau ที่อ่านได้สำหรับ Roblox',
      themeConfig: thai
    }
  },

  markdown: {
    languages: [...luau, { ...mintGrammar, name: 'mint', embeddedLangs: ['luau'] }],
    theme: { light: 'github-light', dark: 'github-dark' }
  },

  themeConfig: {
    outline: { level: [2, 3] },
    socialLinks: [{ icon: 'github', link: repository }],
    notFound: {
      title: 'Page not found',
      quote: 'The link may be old or mistyped. Try the home page.',
      linkLabel: 'Go to the home page',
      linkText: 'Take me home'
    },
    search: {
      provider: 'local',
      options: {
        miniSearch: { options: { tokenize } },
        locales: {
          th: {
            translations: {
              button: { buttonText: 'ค้นหา', buttonAriaLabel: 'ค้นหา' },
              modal: {
                displayDetails: 'แสดงรายละเอียด',
                resetButtonTitle: 'ล้างคำค้น',
                backButtonTitle: 'ปิดการค้นหา',
                noResultsText: 'ไม่พบผลลัพธ์สำหรับ',
                footer: {
                  selectText: 'เลือก',
                  selectKeyAriaLabel: 'Enter',
                  navigateText: 'เลื่อน',
                  navigateUpKeyAriaLabel: 'ลูกศรขึ้น',
                  navigateDownKeyAriaLabel: 'ลูกศรลง',
                  closeText: 'ปิด',
                  closeKeyAriaLabel: 'Esc'
                }
              }
            }
          }
        }
      }
    }
  },

  // Banners of the Thai locale are drawn by the theme from these fields
  // (Decision 3 / D167): nothing about a page's state is written by hand.
  transformPageData(pageData) {
    const path = pageData.relativePath
    if (!path.startsWith('th/')) return
    const source = pageData.frontmatter.translationOf
    const state: Record<string, unknown> = { kind: 'missing-source' }
    if (typeof source === 'string') {
      const file = resolve(pages, source)
      state.englishLink = base + source.replace(/(^|\/)index\.md$/, '$1').replace(/\.md$/, '')
      if (pageData.frontmatter.generated === 'reference') state.kind = 'reference'
      else if (pageData.frontmatter.generated === 'untranslated') state.kind = 'untranslated'
      else if (pageData.frontmatter.generated === 'labels') state.kind = 'labels'
      else {
        state.kind = 'translated'
        state.reviewed = pageData.frontmatter.reviewed === true
        state.stale = !existsSync(file) || sourceHash(readFileSync(file, 'utf8')) !== pageData.frontmatter.sourceHash
      }
    }
    pageData.frontmatter.translation = state
  }
})
