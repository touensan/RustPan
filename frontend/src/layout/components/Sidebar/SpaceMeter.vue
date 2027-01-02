<template>
  <router-link v-if="quota" class="space-meter" :to="canBilling ? '/pan/billing' : '/pan/files'" :title="canBilling ? '查看套餐与余额' : '查看我的文件'">
    <span class="space-title"><span>{{ quota.groupName || '我的空间' }}</span><em v-if="canBilling">{{ quota.paidEntitlement ? '续费' : '扩容' }}</em></span>
    <span class="space-bar" role="progressbar" aria-label="空间使用" :aria-valuenow="usage" aria-valuemin="0" aria-valuemax="100"><i :style="{ width: `${Math.max(usage, 2)}%` }" :class="{ 'is-full': usage >= 90 }" /></span>
    <span class="space-text">{{ formatFileSize(quota.usedBytes) }} / {{ quota.storageBytes === 0 ? '不限' : formatFileSize(quota.storageBytes) }}</span>
  </router-link>
</template>

<script setup lang="ts">
// 侧栏底部常驻的空间用量。切换页面时最多每分钟更新一次，读取失败就不显示。
import { computed, ref, watch } from 'vue'
import { useRoute } from 'vue-router'
import auth from '@/plugins/auth'
import { formatFileSize, getPanQuota, type PanQuota } from '@/api/pan'

const route = useRoute()
const quota = ref<PanQuota | null>(null)
// 管理员关心的是全站数据，个人用量放在首页即可。
const manager = computed(() => auth.hasPermiOr(['pan:manage:file:list', 'pan:manage:user:list', 'pan:manage:moderation:list', 'pan:billing:manage']))
const canBilling = computed(() => auth.hasPermi('pan:billing:list'))
const usage = computed(() => !quota.value?.storageBytes ? 0 : Math.min(100, Math.round((quota.value.usedBytes + quota.value.reservedBytes) / quota.value.storageBytes * 100)))
let loadedAt = 0
watch(() => route.path, async () => {
  if (manager.value || !auth.hasPermi('pan:file:list') || Date.now() - loadedAt < 60_000) return
  loadedAt = Date.now()
  try { quota.value = await getPanQuota() } catch { /* 用量只作参考，不打断页面。 */ }
}, { immediate: true })
</script>

<style scoped>
.space-meter { display: grid !important; flex: none; gap: 7px; width: auto !important; margin: 8px 12px 12px; padding: 12px 13px; border-radius: 12px; background: var(--wy-soft); color: var(--wy-text); font-size: 12px; line-height: 1.4; }
.space-meter:hover { background: var(--wy-soft-strong); }
.space-meter:focus-visible { outline: 2px solid var(--el-color-primary); }
.space-title { display: flex; justify-content: space-between; gap: 8px; font-size: 13px; font-weight: 600; }
.space-title > span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.space-title em { flex: none; color: var(--wy-accent-ink); font-style: normal; font-weight: 500; }
.space-bar { height: 5px; overflow: hidden; border-radius: 5px; background: var(--wy-border); }
.space-bar i { display: block; height: 100%; border-radius: inherit; background: var(--wy-action); }
.space-bar i.is-full { background: var(--el-color-danger); }
.space-text { color: var(--wy-muted); }
.theme-dark .space-meter { background: rgba(255, 255, 255, .07); color: #fff; }
.theme-dark .space-text { color: #b4bcc8; }
</style>
