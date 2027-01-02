<template>
  <svg v-if="paths" class="wy-nav" viewBox="0 0 20 20" fill="currentColor" aria-hidden="true" focusable="false"><path class="wy-nav-line" :d="paths[0]" /><path class="wy-nav-solid" :d="paths[1]" /></svg>
  <svg-icon v-else :icon-class="name || 'list'" />
</template>

<script setup lang="ts">
// 菜单图标：沿用后台保存的图标名，换成同一套单色线条图标；没有对应的仍用原图标。
import { computed } from 'vue'
import { navIcons } from '@/icons/nav'

const props = defineProps<{ name?: string; title?: string }>()
const byTitle: Record<string, string> = { 回收站: 'recycle', 文件回收: 'recycle', 文件管理: 'folder', 我的文件: 'folder', 文件与分享: 'files', 分享管理: 'share', 套餐余额: 'receipt', 套餐管理: 'receipt', 交易与权益: 'receipt', 付费收益: 'money', 付费管理: 'money', 角色管理: 'role', 服务中心: 'apps', 离线任务: 'download', 开放接口: 'api', 运行与诊断: 'pulse' }
const byName: Record<string, string> = {
  dashboard: 'gauge', upload: 'upload', documentation: 'folder', list: 'files', validCode: 'shield', time: 'recycle', email: 'mail', share: 'share', download: 'download', server: 'server', link: 'api', chart: 'chart', shopping: 'cart', money: 'money', message: 'chat', monitor: 'monitor', user: 'user', peoples: 'users', people: 'users', system: 'settings', tool: 'tool', 'tree-table': 'menu', tree: 'org', post: 'post', dict: 'dict', edit: 'edit', log: 'log', job: 'clock', redis: 'cache', 'redis-list': 'cacheList', online: 'online', code: 'code', form: 'form', logininfor: 'login',
}
const paths = computed(() => navIcons[byTitle[props.title || ''] || byName[props.name || ''] || ''])
</script>
