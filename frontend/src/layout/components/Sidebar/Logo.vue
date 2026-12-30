<template>
  <div class="sidebar-logo-container" :class="{ collapse }">
    <router-link class="sidebar-logo-link" to="/" aria-label="白云Rust外链网盘首页">
      <img :src="'/admin/whiteyun.svg'" class="sidebar-logo" alt="Whiteyun" />
      <strong v-if="!collapse">RustPan</strong>
    </router-link>
  </div>
</template>

<script setup lang="ts">
import useSettingsStore from '@/store/modules/settings'
import variables from '@/assets/styles/variables.module.scss'

defineProps({
  collapse: {
    type: Boolean,
    required: true
  }
})

const settingsStore = useSettingsStore()
const sideTheme = computed(() => settingsStore.sideTheme)

// 获取Logo背景色
const getLogoBackground = computed(() => {
  if (settingsStore.isDark) {
    return 'var(--sidebar-bg)'
  }
  if (settingsStore.navType == 3) {
    return variables.menuLightBg
  }
  return sideTheme.value === 'theme-dark' ? variables.menuBg : variables.menuLightBg
})

</script>

<style lang="scss" scoped>
.sidebar-logo-container { position:relative;height:50px;background:v-bind(getLogoBackground);overflow:hidden; }
.sidebar-logo-link { display:flex !important;align-items:center;justify-content:center;width:100%;height:100%; }
.sidebar-logo { display:block;width:34px;height:34px;object-fit:contain; }
.collapse .sidebar-logo { width:36px;height:36px; }
.sidebar-logo-link strong { margin-left:9px;font-size:21px;color:var(--sidebar-logo-text, var(--wy-text, #17335d));letter-spacing:-.02em; }
</style>
