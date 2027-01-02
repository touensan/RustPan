<template>
  <span class="file-tile" :style="size ? { '--tile': `${size}px` } : undefined" aria-hidden="true"><WyIcon :d="icons[type]" /><b v-if="extension" translate="no">{{ extension }}</b></span>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import WyIcon from '@/components/WyIcon.vue'
import { iAudio, iFile, iImage, iText, iVideo, iZip } from '@/icons/line'
import { fileKind, type FileKind } from '@/utils/file-kind'

const props = defineProps<{ name?: string; kind?: string; size?: number }>()
const icons: Record<FileKind, string> = { image: iImage, video: iVideo, audio: iAudio, document: iText, archive: iZip, other: iFile }
const type = computed<FileKind>(() => props.kind && props.kind in icons ? props.kind as FileKind : fileKind(props.name))
// 扩展名只用于展示，过长或没有扩展名时只留图标。
const extension = computed(() => /\.([a-z0-9]{1,4})$/i.exec(props.name || '')?.[1].toUpperCase() || '')
</script>
