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
    return 'transparent'
  }
  return sideTheme.value === 'theme-dark' ? variables.menuBg : 'transparent'
})

</script>

<style lang="scss" scoped>
.sidebar-logo-container { position:relative;flex:none;height:var(--wy-header);background:v-bind(getLogoBackground);overflow:hidden; }
.sidebar-logo-link { display:flex;align-items:center;justify-content:flex-start;width:100%;height:100%;padding:0 18px;box-sizing:border-box; }
.sidebar-logo { display:block;flex:none;width:36px;height:36px;object-fit:contain; }
.sidebar-logo-link strong { margin-left:10px;font-size:18px;font-weight:650;color:var(--sidebar-logo-text, var(--wy-text)); }
.collapse .sidebar-logo-link { justify-content:center;padding:0; }
.nav3 .sidebar-logo-container { height:var(--wy-header);flex-shrink:0;background:transparent !important; }
.nav3 .sidebar-logo-link { width:200px; }
</style>
