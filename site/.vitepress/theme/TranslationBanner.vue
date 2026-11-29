<script setup lang="ts">
// The banners of the Thai locale (D167). The state comes from
// `transformPageData` in config.mts; the texts are here and nowhere else.
import { computed } from 'vue'
import { useData } from 'vitepress'

defineProps<{ home?: boolean }>()
const { frontmatter } = useData()
const state = computed(() => frontmatter.value.translation as
  | { kind: string; englishLink?: string; reviewed?: boolean; stale?: boolean }
  | undefined)
</script>

<template>
  <div v-if="state" class="translation-banners" :class="{ home }">
    <p v-if="state.kind === 'translated' && !state.reviewed" class="translation-banner unreviewed" data-banner="unreviewed">
      หน้านี้แปลโดยใช้เครื่องช่วยแปล และยังไม่ได้รับการตรวจทานจากเจ้าของโปรเจกต์
      หากข้อความไม่ตรงกัน ให้ยึด<a :href="state.englishLink">ต้นฉบับภาษาอังกฤษ</a>เป็นหลัก
      <span lang="en">(Machine-assisted translation, not yet reviewed by the project owner.)</span>
    </p>
    <p v-if="state.kind === 'translated' && state.stale" class="translation-banner stale" data-banner="stale">
      ต้นฉบับภาษาอังกฤษถูกแก้ไขหลังจากที่แปลหน้านี้ เนื้อหาในหน้านี้อาจไม่เป็นปัจจุบัน
      ดู<a :href="state.englishLink">ต้นฉบับภาษาอังกฤษ</a>
      <span lang="en">(This translation may be out of date.)</span>
    </p>
    <p v-if="state.kind === 'untranslated'" class="translation-banner untranslated" data-banner="untranslated">
      หน้านี้ยังไม่มีฉบับภาษาไทย เนื้อหาด้านล่างเป็นต้นฉบับภาษาอังกฤษ
      (<a :href="state.englishLink">เปิดหน้าภาษาอังกฤษ</a>)
      <span lang="en">(Not translated yet.)</span>
    </p>
    <p v-if="state.kind === 'reference'" class="translation-banner reference" data-banner="reference">
      หน้าอ้างอิงนี้สร้างจากซอร์สโค้ดของ Mint โดยอัตโนมัติ จึงคงไว้เป็นภาษาอังกฤษเพื่อให้ตรงกับโค้ดเสมอ
      <span lang="en">(Generated reference, kept in English.)</span>
    </p>
    <p v-if="state.kind === 'labels'" class="translation-banner reference" data-banner="labels">
      หน้านี้สร้างจากข้อมูลของโปรเจกต์โดยอัตโนมัติ หัวข้อเป็นภาษาไทย ส่วนบันทึกของแต่ละรายการคงไว้เป็นภาษาอังกฤษตามต้นฉบับ
      (<a :href="state.englishLink">เปิดหน้าภาษาอังกฤษ</a>)
      <span lang="en">(Generated page: Thai labels, notes kept in English.)</span>
    </p>
    <p v-if="state.kind === 'missing-source'" class="translation-banner stale" data-banner="missing-source">
      หน้านี้ไม่ได้ระบุต้นฉบับภาษาอังกฤษ
    </p>
  </div>
</template>
