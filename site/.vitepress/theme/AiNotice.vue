<script setup lang="ts">
// The AI-authorship notice (Round 11, M4). One copy of each wording, for the
// whole site: the layout slot renders this above every page, including the
// pages with a sidebar and both home pages. The Thai sentence is
// AI-written and is marked in docs/SITE_THAI_REVIEW.md and in PROGRESS.md
// for the owner to read; the English sentence is the wording the owner set.
import { computed } from 'vue'
import { useData } from 'vitepress'

const { lang } = useData()
const thai = computed(() => lang.value.startsWith('th'))
</script>

<template>
  <aside class="ai-notice" role="note">
    <p v-if="thai">โค้ดทั้งหมดในโปรเจกต์นี้เขียนโดย AI coding agents ที่ทำงานภายใต้การกำกับของเจ้าของโปรเจกต์ (I3nyx) เผยแพร่ตามสภาพ ไม่มีการรับประกันการสนับสนุน</p>
    <p v-else>All of the code in this project was written by AI coding agents, working under the direction of the owner (I3nyx). It is published as-is, with no support promised.</p>
  </aside>
</template>
