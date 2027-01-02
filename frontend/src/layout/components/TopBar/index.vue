<template>
  <el-menu class="topbar-menu" :ellipsis="false" :default-active="activeMenu" :active-text-color="theme" mode="horizontal">
    <sidebar-item :key="route.path + index" v-for="(route, index) in topMenus" :item="route" :base-path="route.path" />

    <el-sub-menu index="more" class="el-sub-menu__hide-arrow" v-if="moreRoutes.length > 0">
      <template #title>
        <span>更多菜单</span>
      </template>
      <sidebar-item :key="route.path + index" v-for="(route, index) in moreRoutes" :item="route" :base-path="route.path" />
    </el-sub-menu>
  </el-menu>
</template>

<script setup lang="ts">
import SidebarItem from '../Sidebar/SidebarItem.vue'
import useAppStore from '@/store/modules/app'
import useSettingsStore from '@/store/modules/settings'
import usePermissionStore from '@/store/modules/permission'

const route = useRoute()
const appStore = useAppStore()
const settingsStore = useSettingsStore()
const permissionStore = usePermissionStore()

const sidebarRouters = computed(() => permissionStore.sidebarRouters)
const theme = computed(() => settingsStore.theme)
const device = computed(() => appStore.device)
const activeMenu = computed(() => {
  const { meta, path } = route
  if (meta.activeMenu) {
    return meta.activeMenu
  }
  return path
})

const visibleNumber = ref<number>(5)
const topMenus = computed(() => {
  return permissionStore.sidebarRouters.filter((f: any) => !f.hidden && !f.meta?.navigationDivider).slice(0, visibleNumber.value)
})
const moreRoutes = computed(() => {
  return permissionStore.sidebarRouters.filter((f: any) => !f.hidden && !f.meta?.navigationDivider).slice(visibleNumber.value)
})
function setVisibleNumber(): void {
  const width = document.body.getBoundingClientRect().width / 3
  visibleNumber.value = Math.max(1, parseInt(String(width / 85)))
}

onMounted(() => {
  window.addEventListener('resize', setVisibleNumber)
})
onBeforeUnmount(() => {
  window.removeEventListener('resize', setVisibleNumber)
})

onMounted(() => {
  setVisibleNumber()
})
</script>

<style lang="scss">
/* 顶部菜单：与顶栏同底色，选中项是圆角块 */
.topbar-menu.el-menu--horizontal { --el-menu-bg-color: transparent; align-items: center; gap: 4px; height: auto !important; border-bottom: 0; background: transparent !important; }
.topbar-menu.el-menu--horizontal > .el-menu-item, .topbar-menu.el-menu--horizontal > .el-sub-menu > .el-sub-menu__title {
  height: 36px !important; margin: 0 !important; padding: 0 12px !important; border: 0 !important; border-radius: 9px; background: transparent !important; color: var(--wy-regular) !important; line-height: 36px !important;
}
.topbar-menu.el-menu--horizontal > .el-menu-item:hover, .topbar-menu.el-menu--horizontal > .el-sub-menu > .el-sub-menu__title:hover { background: var(--wy-soft-strong) !important; }
.topbar-menu.el-menu--horizontal > .el-menu-item.is-active, .topbar-menu.el-menu--horizontal > .el-sub-menu.is-active > .el-sub-menu__title { background: var(--wy-soft-strong) !important; color: var(--wy-text) !important; font-weight: 600; }
.topbar-menu :is(.svg-icon, .wy-nav) { width: 18px; height: 18px; margin-right: 7px; vertical-align: -4px; }
.topbar-menu .el-sub-menu .el-sub-menu__icon-arrow { position: static; margin: 0 0 0 6px; vertical-align: middle; }
</style>
