<template>
  <div :class="['sidebar-theme-wrapper', {'has-logo':showLogo, 'is-collapsed':isCollapse}, sideTheme]" class="sidebar-container">
    <logo v-if="showLogo" :collapse="isCollapse" />
    <el-scrollbar wrap-class="scrollbar-wrapper">
      <el-menu
        :default-active="activeMenu"
        :collapse="isCollapse"
        :background-color="getMenuBackground"
        :text-color="getMenuTextColor"
        :unique-opened="true"
        :active-text-color="theme"
        :collapse-transition="false"
        mode="vertical"
        :class="sideTheme"
      >
        <template v-for="(route, index) in sidebarRouters" :key="route.path + index">
          <div
            v-if="route.meta?.navigationDivider"
            class="account-divider"
            role="separator"
            :aria-label="route.meta.title"
            :title="route.meta.title"
          >
            <span class="account-divider__label">{{ route.meta.title }}</span>
          </div>
          <sidebar-item v-else :item="route" :base-path="route.path" />
        </template>
      </el-menu>
    </el-scrollbar>
    <space-meter v-if="!isCollapse || appStore.device === 'mobile'" />
  </div>
</template>

<script setup lang="ts">
import Logo from './Logo.vue'
import SidebarItem from './SidebarItem.vue'
import SpaceMeter from './SpaceMeter.vue'
import variables from '@/assets/styles/variables.module.scss'
import useAppStore from '@/store/modules/app'
import useSettingsStore from '@/store/modules/settings'
import usePermissionStore from '@/store/modules/permission'

const route = useRoute()
const appStore = useAppStore()
const settingsStore = useSettingsStore()
const permissionStore = usePermissionStore()

const sidebarRouters = computed(() => permissionStore.sidebarRouters)
const showLogo = computed(() => settingsStore.sidebarLogo)
const sideTheme = computed(() => settingsStore.sideTheme)
const theme = computed(() => settingsStore.theme)
const isCollapse = computed(() => !appStore.sidebar.opened)

// 获取菜单背景色
const getMenuBackground = computed(() => {
  if (settingsStore.isDark) {
    return 'var(--sidebar-bg)'
  }
  return sideTheme.value === 'theme-dark' ? variables.menuBg : 'var(--wy-surface)'
})

// 获取菜单文字颜色
const getMenuTextColor = computed(() => {
  if (settingsStore.isDark) {
    return 'var(--sidebar-text)'
  }
  return sideTheme.value === 'theme-dark' ? variables.menuText : variables.menuLightText
})

const activeMenu = computed(() => {
  const { meta, path } = route
  if (meta.activeMenu) {
    return meta.activeMenu
  }
  return path
})
</script>

<style lang="scss" scoped>
.sidebar-container {
  display: flex;
  flex-direction: column;
  background-color: v-bind(getMenuBackground);
  
  .scrollbar-wrapper {
    background-color: v-bind(getMenuBackground);
  }

  .el-menu {
    border: none;
    height: 100%;
    width: 100% !important;
    
    .el-menu-item, .el-sub-menu__title {
      &:hover {
        background-color: var(--menu-hover, rgba(0, 0, 0, 0.06)) !important;
      }
    }

    .el-menu-item {
      color: v-bind(getMenuTextColor);
      
      &.is-active {
        color: var(--menu-active-text, #1769e0);
        background-color: var(--menu-hover, rgba(0, 0, 0, 0.06)) !important;
      }
    }

    .el-sub-menu__title {
      color: v-bind(getMenuTextColor);
    }
  }

  .account-divider {
    margin: 12px 20px 6px;
    padding-top: 14px;
    border-top: 1px solid var(--wy-line);
    color: var(--wy-muted);
    font-size: 12px;
    line-height: 18px;
    user-select: none;
  }

  &.theme-dark .account-divider { border-color: rgba(255, 255, 255, .1); color: v-bind(getMenuTextColor); }
  .account-divider__label { white-space: nowrap; }

  &.is-collapsed .account-divider { margin: 10px 16px; padding: 0; }
  &.is-collapsed .account-divider__label { display: none; }
}
</style>
