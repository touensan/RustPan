<template>
  <article class="markdown-preview" aria-label="Markdown 预览" v-html="rendered" />
</template>

<script setup lang="ts">
import { computed } from 'vue'
import { renderMarkdown } from '@/utils/render-markdown'
const props = defineProps<{ text: string }>()
const rendered = computed(() => renderMarkdown(props.text))
</script>

<style scoped>
.markdown-preview { box-sizing:border-box;width:100%;max-height:65vh;padding:20px;overflow:auto;color:var(--el-text-color-primary);background:var(--el-bg-color);border-radius:8px;line-height:1.75;overflow-wrap:anywhere;font-size:14px;text-align:left; }
.markdown-preview :deep(h1),.markdown-preview :deep(h2),.markdown-preview :deep(h3),.markdown-preview :deep(h4) { line-height:1.4;margin:1.3em 0 .65em;font-weight:700;color:inherit; }
.markdown-preview :deep(h1) { font-size:1.7em;padding-bottom:.35em;border-bottom:1px solid var(--el-border-color); }
.markdown-preview :deep(h2) { font-size:1.4em; }
.markdown-preview :deep(h3) { font-size:1.2em; }
.markdown-preview :deep(> :first-child) { margin-top:0; }
.markdown-preview :deep(p) { margin:.7em 0; }
.markdown-preview :deep(ul),.markdown-preview :deep(ol) { padding-left:1.8em;margin:.7em 0; }
.markdown-preview :deep(ul) { list-style:disc; }
.markdown-preview :deep(ol) { list-style:decimal; }
.markdown-preview :deep(blockquote) { margin:1em 0;padding:.25em 1em;border-left:4px solid var(--el-color-primary-light-5);background:var(--el-fill-color-light);color:var(--el-text-color-regular); }
.markdown-preview :deep(table) { display:block;max-width:100%;overflow-x:auto;border-collapse:collapse;margin:1em 0; }
.markdown-preview :deep(th),.markdown-preview :deep(td) { border:1px solid var(--el-border-color);padding:8px 12px;min-width:80px;text-align:left; }
.markdown-preview :deep(th) { background:var(--el-fill-color-light);font-weight:600; }
.markdown-preview :deep(pre) { overflow:auto;padding:14px;background:var(--el-fill-color-light);border-radius:6px;white-space:pre;line-height:1.5; }
.markdown-preview :deep(code) { font-family:ui-monospace,SFMono-Regular,Consolas,monospace;font-size:.92em;background:var(--el-fill-color-light);padding:.1em .3em;border-radius:3px; }
.markdown-preview :deep(pre code) { padding:0; }
.markdown-preview :deep(hr) { border:0;border-top:1px solid var(--el-border-color);margin:1.5em 0; }
.markdown-preview :deep(a) { color:var(--el-color-primary);text-decoration:underline; }
@media(max-width:680px){.markdown-preview{padding:14px;font-size:13px}}
</style>
