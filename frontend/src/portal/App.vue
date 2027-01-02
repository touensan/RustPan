<template>
  <div class="portal-shell">
    <header class="portal-header" :class="{ 'fast-header': fastHost }">
      <div class="header-inner">
        <a v-if="fastHost" class="brand rustpan-brand" :href="`${accountBase}/upload`"
          ><img :src="'/admin/whiteyun.svg'" alt="Whiteyun" /><span>{{ site?.site.title || '白云Rust外链网盘' }}</span><small class="fast-brand-label">高速上传</small></a
        ><router-link v-else class="brand rustpan-brand" to="/"><img :src="'/admin/whiteyun.svg'" alt="Whiteyun" /><span>{{ site?.site.title || '白云Rust外链网盘' }}</span></router-link>
        <nav :aria-label="fastHost ? '高速上传工具栏' : '主要导航'">
          <div v-if="!fastHost" id="portal-links" class="home-links" :class="{ 'is-open': menuOpen }" @click="closeMenu">
            <router-link class="home-nav" :class="{ 'is-active': route.path === '/' }" to="/">首页</router-link>
            <router-link class="home-nav" :class="{ 'is-active': route.path === '/upload' }" to="/upload">上传文件</router-link>
            <router-link class="home-nav" :class="{ 'is-active': route.path === '/api-docs' }" to="/api-docs">API 文档</router-link>
            <router-link class="home-nav" :class="{ 'is-active': route.path === '/about' }" to="/about">关于本站</router-link>
            <el-select v-model="selectedLocale" class="language-select" @click.stop aria-label="语言" :teleported="true" popper-class="portal-language-menu" @change="switchLanguage"><el-option v-for="language in portalLanguages" :key="language[0]" :label="language[1]" :value="language[0]" /></el-select>
          </div>
          <button class="icon-button" type="button" :aria-label="dark ? '切换浅色主题' : '切换深色主题'" @click="toggleTheme"><WyIcon :d="dark ? iSun : iMoon" /></button>
          <span class="account-actions"
            ><template v-if="fastHost"
              ><span class="fast-account"
                ><span><small>当前身份</small><strong>{{ uploadIdentity }}</strong></span
                ></span
              ><a class="login-link" :href="`${accountBase}/upload`">返回主站</a></template
            ><a v-else-if="loggedIn" class="admin-link" href="/admin/index">控制台</a><template v-else><a class="login-link" :href="`${accountBase}/admin/login`">登录</a><a v-if="site?.auth.enabled && site.auth.allowRegister && site.auth.mode !== 'oauth_only'" class="admin-link" :href="`${accountBase}/admin/register`">注册</a></template></span
          >
          <button v-if="!fastHost" class="icon-button menu-button" type="button" aria-label="主要导航" aria-controls="portal-links" :aria-expanded="menuOpen" @click.stop="menuOpen = !menuOpen"><WyIcon :d="menuOpen ? iClose : iMenu" /></button>
        </nav>
      </div>
    </header>
    <main class="portal-main">
      <el-alert v-if="siteError" :title="siteError" type="warning" :closable="false" class="site-notice"><el-button link @click="loadSite">重新加载站点信息</el-button></el-alert
      ><router-view v-slot="{ Component }"><component :is="Component" :site="site" :logged-in="loggedIn" @upload-identity="uploadIdentity = $event" @open-contact="contactVisible = true" /></router-view>
    </main>
    <footer v-if="!fastHost" class="portal-footer">
      <div><router-link to="/">白云Rust外链网盘</router-link><span>文件存储与分享</span></div>
      <div class="footer-links">
        <router-link to="/about">关于本站</router-link><el-button v-if="site?.contact.contactEnabled" link @click="contactVisible = true">{{ site.contact.contactTitle || '联系站长' }}</el-button
        ><el-button v-if="site?.contact.termsText" link @click="textDialog = 'terms'">服务条款</el-button><el-button v-if="site?.contact.privacyText" link @click="textDialog = 'privacy'">隐私说明</el-button><a v-if="site?.site.icpNo" href="https://beian.miit.gov.cn/" target="_blank" rel="noopener noreferrer">{{ site.site.icpNo }}</a>
      </div>
    </footer>
    <el-dialog v-model="contactVisible" :title="site?.contact.contactTitle || '联系站长'" width="min(480px, calc(100vw - 28px))"
      ><p class="plain-content">
        {{ site?.contact.contactText || '可通过下列方式联系站长。' }}
      </p>
      <p v-if="site?.contact.contactEmail">
        <a :href="`mailto:${site.contact.contactEmail}`">{{ site.contact.contactEmail }}</a>
      </p>
      <p v-if="safeUrl(site?.contact.contactUrl)">
        <a :href="safeUrl(site?.contact.contactUrl)" target="_blank" rel="noopener noreferrer">打开联络页面</a>
      </p>
      <img v-if="safeUrl(site?.contact.contactQrUrl)" class="contact-qr" :src="safeUrl(site?.contact.contactQrUrl)" alt="站长联络二维码"
    /></el-dialog>
    <el-dialog :model-value="!!textDialog" :title="textDialog === 'terms' ? '服务条款' : '隐私说明'" width="min(680px, calc(100vw - 28px))" @update:model-value="textDialog = ''"
      ><p class="plain-content">
        {{ textDialog === 'terms' ? site?.contact.termsText : site?.contact.privacyText }}
      </p></el-dialog
    >
  </div>
</template>
<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import WyIcon from '@/components/WyIcon.vue'
import { iClose, iMenu, iMoon, iSun } from '@/icons/line'
import { getToken } from '@/utils/auth'
import { getPortalSite, safeUrl, type PortalSite } from './api'
import { transferConfig } from '@/utils/pan-transfer'
import { localizedPath, portalLanguages, portalLocale, type PortalLocale } from './languages'
const site = ref<PortalSite>(),
  siteError = ref(''),
  contactVisible = ref(false),
  textDialog = ref(''),
  loggedIn = ref(false),
  uploadIdentity = ref('验证中…')
const fastHost = document.documentElement.dataset.uploadHost === location.hostname
const accountBase = ref('')
const route = useRoute()
const router = useRouter()
const dark = ref(false)
const menuOpen = ref(false)
function closeMenu(event: MouseEvent) {
  if ((event.target as Element).closest('a')) menuOpen.value = false
}
const closeMenuOutside = () => { menuOpen.value = false }
watch(menuOpen, open => {
  document.removeEventListener('click', closeMenuOutside)
  if (open) document.addEventListener('click', closeMenuOutside)
})
const selectedLocale = ref<PortalLocale>(portalLocale)
function switchLanguage(locale: PortalLocale) {
  if (locale !== portalLocale) location.assign(localizedPath(`${location.pathname}${location.search}${location.hash}`, locale))
}
function applyTheme() {
  document.documentElement.classList.toggle('dark', dark.value)
}
function toggleTheme() {
  dark.value = !dark.value
  applyTheme()
  try {
    localStorage.setItem('vueuse-color-scheme', dark.value ? 'dark' : 'light')
  } catch {
    /* Theme still works without storage. */
  }
}
async function loadSite() {
  siteError.value = ''
  try {
    site.value = await getPortalSite()
    if (location.pathname === '/') document.title = site.value.site.title || '白云Rust外链网盘'
  } catch (error) {
    siteError.value = error instanceof Error ? error.message : '暂时无法加载站点信息'
  }
}
async function checkSession() {
  const token = getToken()
  loggedIn.value = !!token
  if (!token) return
  try {
    const response = await fetch('/api/getInfo', {
      headers: { Authorization: `Bearer ${token}` },
      cache: 'no-store',
    })
    const body = await response.json()
    loggedIn.value = response.ok && body?.code === 200
  } catch {
    loggedIn.value = false
  }
}
function escapeBack(event: KeyboardEvent) {
  if (event.key === 'Escape' && menuOpen.value) { menuOpen.value = false; return }
  if (event.key !== 'Escape' || route.path === '/') return
  // Element Plus can unmount the viewer before this document listener runs.
  if (event.composedPath().some(node => node instanceof Element && node.matches('.el-image-viewer__wrapper'))) return
  if (document.querySelector('.el-image-viewer__wrapper, .el-overlay:not([style*="display: none"])')) return
  event.preventDefault()
  void router.push('/')
}
onMounted(() => {
  document.addEventListener('keydown', escapeBack)
  try {
    const handoff = new URLSearchParams(location.hash.slice(1)),
      requested = handoff.get('upload-theme')
    if (requested === 'light' || requested === 'dark') {
      localStorage.setItem('vueuse-color-scheme', requested)
      history.replaceState(history.state, '', location.pathname + location.search)
    }
    const saved = localStorage.getItem('vueuse-color-scheme')
    dark.value = saved === 'dark' || ((!saved || saved === 'auto') && matchMedia('(prefers-color-scheme: dark)').matches)
  } catch {
    dark.value = false
  }
  applyTheme()
  void loadSite()
  void checkSession()
  void transferConfig()
    .then((config) => {
      accountBase.value = config.siteBaseUrl && config.siteBaseUrl !== location.origin ? config.siteBaseUrl : ''
    })
    .catch(() => {})
})
onBeforeUnmount(() => {
  document.removeEventListener('keydown', escapeBack)
  document.removeEventListener('click', closeMenuOutside)
})
</script>
<style scoped>
.language-select {
  width: 124px;
  margin-left: 6px;
}
.language-select :deep(.el-select__wrapper) {
  min-height: 36px;
  box-shadow: none;
}
@media (max-width: 900px) {
  .language-select {
    width: 100%;
    margin: 6px 0 0;
  }
  .language-select :deep(.el-select__wrapper) {
    background: var(--wy-soft);
  }
}
</style>
