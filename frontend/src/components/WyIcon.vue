<template>
  <svg class="wy-icon" viewBox="0 0 20 20" fill="currentColor" aria-hidden="true" focusable="false"><path :d="d" /></svg>
</template>

<script setup lang="ts">
// 路径来自 @/icons/line，按需引入，例如 <WyIcon :d="iUpload" />
defineProps<{ d: string }>()
</script>
