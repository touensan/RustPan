<template>
  <button class="hamburger" type="button" :aria-label="isActive ? '收起菜单' : '展开菜单'" @click="toggleClick">
    <WyIcon :d="iMenu" />
  </button>
</template>

<script setup lang="ts">
import WyIcon from '@/components/WyIcon.vue'
import { iMenu } from '@/icons/line'

defineProps({
  isActive: {
    type: Boolean,
    default: false
  }
})

const emit = defineEmits()
const toggleClick = () => {
  emit('toggleClick')
}
</script>

<style scoped>
.hamburger {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 36px;
  height: 36px;
  padding: 0;
  border: 0;
  border-radius: var(--wy-r-sm);
  background: transparent;
  color: var(--wy-regular);
  cursor: pointer;
  -webkit-tap-highlight-color: transparent;
}

.hamburger:hover {
  background: var(--wy-soft-strong);
}

.hamburger:focus-visible {
  outline: 2px solid var(--el-color-primary);
}
</style>
