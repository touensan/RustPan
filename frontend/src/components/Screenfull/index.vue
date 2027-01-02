<template>
  <button class="nav-tool" type="button" :aria-label="isFullscreen ? '退出全屏' : '全屏'" @click="toggle">
    <WyIcon :d="isFullscreen ? iShrink : iExpand" />
  </button>
</template>

<script setup lang="ts">
import { useFullscreen } from '@vueuse/core'
import WyIcon from '@/components/WyIcon.vue'
import { iExpand, iShrink } from '@/icons/line'

const { isFullscreen, toggle } = useFullscreen()
</script>
