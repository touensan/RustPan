<template>
  <nav v-if="visible" class="mobile-tabs" aria-label="常用功能">
    <router-link v-for="tab in tabs" :key="tab.path" :to="tab.path" :class="{ 'is-active': active === tab.path, 'is-main': tab.main }" :aria-current="active === tab.path ? 'page' : undefined">
      <i><svg class="wy-nav" viewBox="0 0 20 20" fill="currentColor" aria-hidden="true"><path :d="navIcons[tab.icon][active === tab.path || tab.main ? 1 : 0]" /></svg></i><span>{{ tab.label }}</span>
    </router-link>
  </nav>
</template>

<script setup lang="ts">
// 手机底部导航：只放用户侧最常用的几项，管理页面仍用左上角菜单。
import { computed, onUnmounted, watchEffect } from 'vue'
import { useRoute } from 'vue-router'
import auth from '@/plugins/auth'
import useAppStore from '@/store/modules/app'
import { navIcons } from '@/icons/nav'

const route = useRoute()
const app = useAppStore()
const tabs = computed(() => [
  { path: '/index', label: '首页', icon: 'home', show: true },
  { path: '/pan/files', label: '文件', icon: 'folder', show: true },
  { path: '/pan/upload', label: '上传', icon: 'upload', main: true, show: auth.hasPermi('pan:file:upload') },
  { path: '/pan/shares', label: '分享', icon: 'share', show: auth.hasPermi('pan:share:list') },
  { path: '/account', label: '我的', icon: 'user', show: true },
].filter(tab => tab.show))
const active = computed(() => route.path.startsWith('/account') || route.path.startsWith('/user/') || route.path === '/pan/account' ? '/account' : route.path)
const visible = computed(() => app.device === 'mobile' && auth.hasPermi('pan:file:list') && /^\/(index|account|pan|user)(\/|$)/.test(route.path))
// 页面底部留白跟随导航高度，避免最后一行被挡住。
watchEffect(() => { document.documentElement.style.setProperty('--wy-tabbar', visible.value ? '58px' : '0px') })
onUnmounted(() => document.documentElement.style.removeProperty('--wy-tabbar'))
</script>

<style scoped>
.mobile-tabs { position: fixed; z-index: 90; right: 0; bottom: 0; left: 0; display: grid; grid-auto-columns: minmax(0, 1fr); grid-auto-flow: column; padding: 5px 8px max(5px, env(safe-area-inset-bottom)); border-top: 1px solid var(--wy-line); background: var(--wy-surface); }
.mobile-tabs a { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 2px; min-height: 48px; border-radius: 12px; color: var(--wy-muted); font-size: 11px; line-height: 14px; -webkit-tap-highlight-color: transparent; }
.mobile-tabs a:focus-visible { outline: 2px solid var(--el-color-primary); outline-offset: -2px; }
.mobile-tabs i { display: inline-flex; align-items: center; justify-content: center; height: 24px; }
.mobile-tabs .wy-nav { width: 22px; height: 22px; color: inherit; }
.mobile-tabs a.is-active { color: var(--wy-accent-ink); font-weight: 600; }
.mobile-tabs a.is-main i { width: 42px; height: 26px; border-radius: 9px; background: var(--wy-ink); color: var(--wy-on-ink); }
.mobile-tabs a.is-main .wy-nav { width: 18px; height: 18px; }
</style>
