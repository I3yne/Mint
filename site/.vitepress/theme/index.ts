import { h } from 'vue'
import DefaultTheme from 'vitepress/theme'
import TranslationBanner from './TranslationBanner.vue'
import AiNotice from './AiNotice.vue'
import './custom.css'

// The layout-top slot renders above every page (doc, home, page, not-found),
// with or without a sidebar: it carries the AI-authorship notice site-wide.
export default {
  extends: DefaultTheme,
  Layout: () => h(DefaultTheme.Layout, null, {
    'layout-top': () => h(AiNotice),
    'doc-before': () => h(TranslationBanner),
    'home-hero-before': () => h(TranslationBanner, { home: true })
  })
}
