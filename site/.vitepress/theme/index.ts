import { h } from 'vue'
import DefaultTheme from 'vitepress/theme'
import TranslationBanner from './TranslationBanner.vue'
import './custom.css'

export default {
  extends: DefaultTheme,
  Layout: () => h(DefaultTheme.Layout, null, {
    'doc-before': () => h(TranslationBanner),
    'home-hero-before': () => h(TranslationBanner, { home: true })
  })
}
