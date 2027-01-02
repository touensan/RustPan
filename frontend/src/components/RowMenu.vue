<template>
  <el-dropdown v-if="items.length" trigger="click" placement="bottom-end" @command="(key: string) => emit('select', key)">
    <button class="icon-btn" type="button" :aria-label="label" :disabled="disabled"><WyIcon :d="iMore" /></button>
    <template #dropdown><el-dropdown-menu>
      <el-dropdown-item v-for="item in items" :key="item.key" :command="item.key" :disabled="item.disabled" :divided="item.divided" :class="{ 'is-danger': item.danger }"><WyIcon v-if="item.icon" :d="item.icon" /><span>{{ item.label }}</span></el-dropdown-item>
    </el-dropdown-menu></template>
  </el-dropdown>
</template>

<script lang="ts">
export interface RowMenuItem { key: string; label: string; icon?: string; danger?: boolean; divided?: boolean; disabled?: boolean }
</script>
<script setup lang="ts">
// 每行最多露出一两个常用图标，其余操作收进这里。
import WyIcon from '@/components/WyIcon.vue'
import { iMore } from '@/icons/line'

withDefaults(defineProps<{ items: RowMenuItem[]; label?: string; disabled?: boolean }>(), { label: '更多操作', disabled: false })
const emit = defineEmits<{ select: [key: string] }>()
</script>
