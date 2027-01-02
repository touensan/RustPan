<template>
  <div class="navbar" :class="'nav' + settingsStore.navType">
    <hamburger id="hamburger-container" :is-active="appStore.sidebar.opened" class="hamburger-container" @toggleClick="toggleSideBar" />
    <router-link v-if="appStore.device === 'mobile' && settingsStore.navType == 1" to="/" class="navbar-brand" aria-label="白云Rust外链网盘首页"><img class="navbar-logo" :src="'/admin/whiteyun.svg'" alt="Whiteyun" /><strong>RustPan</strong></router-link>
    <breadcrumb v-else-if="settingsStore.navType == 1" id="breadcrumb-container" class="breadcrumb-container" />
    <top-nav v-if="settingsStore.navType == 2" id="topmenu-container" class="topmenu-container" />
    <template v-if="settingsStore.navType == 3">
      <logo v-show="settingsStore.sidebarLogo" :collapse="false"></logo>
      <top-bar id="topbar-container" class="topbar-container" />
    </template>

    <div class="right-menu">
      <header-search v-if="appStore.device !== 'mobile'" id="header-search" :compact="settingsStore.navType != 1" />
      <el-tooltip content="主题模式" effect="dark" placement="bottom">
        <button class="nav-tool theme-switch-wrapper" type="button" aria-label="切换白天和夜间模式" @click="toggleTheme">
          <WyIcon :d="settingsStore.isDark ? iSun : iMoon" />
        </button>
      </el-tooltip>
      <template v-if="appStore.device !== 'mobile'">
        <screenfull id="screenfull" />

        <el-tooltip content="布局大小" effect="dark" placement="bottom">
          <size-select id="size-select" />
        </el-tooltip>

        <header-notice id="header-notice" />
      </template>

      <el-dropdown @command="handleCommand" class="avatar-container" trigger="hover">
        <div class="avatar-wrapper">
          <img :src="userStore.avatar" class="user-avatar" alt="" />
          <span class="user-nickname">{{ userStore.nickName }}</span>
        </div>
        <template #dropdown>
          <el-dropdown-menu>
            <router-link to="/account">
              <el-dropdown-item>个人中心</el-dropdown-item>
            </router-link>
            <el-dropdown-item command="setLayout" v-if="settingsStore.showSettings">
                <span>布局设置</span>
            </el-dropdown-item>
            <el-dropdown-item command="lockScreen">
                <span>锁定屏幕</span>
            </el-dropdown-item>
            <el-dropdown-item divided command="logout">
              <span>退出登录</span>
            </el-dropdown-item>
          </el-dropdown-menu>
        </template>
      </el-dropdown>
    </div>
  </div>
</template>

<script setup lang="ts">
import { ElMessageBox } from 'element-plus'
import Breadcrumb from '@/components/Breadcrumb/index.vue'
import TopNav from './TopNav/index.vue'
import TopBar from './TopBar/index.vue'
import Logo from './Sidebar/Logo.vue'
import Hamburger from '@/components/Hamburger/index.vue'
import Screenfull from '@/components/Screenfull/index.vue'
import SizeSelect from '@/components/SizeSelect/index.vue'
import HeaderSearch from '@/components/HeaderSearch/index.vue'
import useAppStore from '@/store/modules/app'
import useUserStore from '@/store/modules/user'
import useLockStore from '@/store/modules/lock'
import useSettingsStore from '@/store/modules/settings'
import HeaderNotice from './HeaderNotice'
import WyIcon from '@/components/WyIcon.vue'
import { iMoon, iSun } from '@/icons/line'

const route = useRoute()
const router = useRouter()
const appStore = useAppStore()
const userStore = useUserStore()
const lockStore = useLockStore()
const settingsStore = useSettingsStore()

function toggleSideBar(): void {
  appStore.toggleSideBar()
}

function handleCommand(command: string): void {
  switch (command) {
    case "setLayout":
      setLayout()
      break
    case "lockScreen":
      lockScreen()
      break
    case "logout":
      logout()
      break
    default:
      break
  }
}

function logout(): void {
  ElMessageBox.confirm('确定注销并退出系统吗？', '提示', {
    confirmButtonText: '确定',
    cancelButtonText: '取消',
    type: 'warning'
  }).then(() => {
    userStore.logOut().then(() => {
      location.href = import.meta.env.BASE_URL + 'login'
    })
  }).catch(() => { })
}

const emits = defineEmits(['setLayout'])
function setLayout(): void {
  emits('setLayout')
}

function lockScreen() {
  const currentPath = route.fullPath
  lockStore.lockScreen(currentPath)
  router.push('/lock')
}

async function toggleTheme(event?: MouseEvent): Promise<void> {
  const x = event?.clientX || window.innerWidth / 2
  const y = event?.clientY || window.innerHeight / 2
  const wasDark = settingsStore.isDark

  const isReducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches
  const isSupported = typeof (document as any).startViewTransition === 'function' && !isReducedMotion

  if (!isSupported) {
    settingsStore.toggleTheme()
    return
  }

  try {
    const transition = document.startViewTransition(async () => {
      await new Promise((resolve) => setTimeout(resolve, 10))
      settingsStore.toggleTheme()
      await nextTick()
    })
    await transition.ready

    const endRadius = Math.hypot(Math.max(x, window.innerWidth - x), Math.max(y, window.innerHeight - y))
    const clipPath = [`circle(0px at ${x}px ${y}px)`, `circle(${endRadius}px at ${x}px ${y}px)`]
    document.documentElement.animate(
      {
        clipPath: !wasDark ? [...clipPath].reverse() : clipPath
      }, {
        duration: 650,
        easing: "cubic-bezier(0.4, 0, 0.2, 1)",
        fill: "forwards",
        pseudoElement: !wasDark ? "::view-transition-old(root)" : "::view-transition-new(root)"
      }
    )
    await transition.finished
  } catch (error) {
    console.warn("View transition failed, falling back to immediate toggle:", error)
    settingsStore.toggleTheme()
  }
}
</script>

<style lang='scss' scoped>
.navbar.nav3 {
  .hamburger-container {
    display: none !important;
  }
}

.navbar {
  position: relative;
  display: flex;
  align-items: center;
  box-sizing: border-box;
  height: var(--wy-header);
  padding: 0 20px 0 14px;
  border-bottom: 1px solid var(--wy-line);
  background: var(--navbar-bg);
  overflow: hidden;

  .hamburger-container {
    flex-shrink: 0;
    margin-right: 6px;
  }

  .breadcrumb-container {
    flex-shrink: 0;
  }

  .navbar-brand {
    display: flex;
    align-items: center;
    gap: 9px;
    color: var(--wy-text);
    font-size: 17px;
  }

  .navbar-logo {
    display: block;
    width: 34px;
    height: 34px;
    object-fit: contain;
  }

  .topmenu-container {
    position: absolute;
    left: 64px;
  }

  .topbar-container {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    overflow: hidden;
    margin-left: 8px;
  }

  .right-menu {
    display: flex;
    align-items: center;
    gap: 4px;
    height: 100%;
    margin-left: auto;

    :deep(.nav-tool),
    .nav-tool {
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
      font-size: 18px;
      cursor: pointer;
      transition: background .15s, color .15s;

      &:hover {
        background: var(--wy-soft);
        color: var(--wy-text);
      }

      &:focus-visible {
        outline: 2px solid var(--el-color-primary);
      }
    }
  }

  .avatar-wrapper {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 38px;
    margin-left: 6px;
    padding: 0 10px 0 4px;
    border-radius: 11px;
    color: var(--wy-text);
    cursor: pointer;
    outline: none;
    transition: background .15s;

    &:hover {
      background: var(--wy-soft-strong);
    }

    .user-avatar {
      width: 30px;
      height: 30px;
      border-radius: 9px;
      object-fit: cover;
    }

    .user-nickname {
      max-width: 120px;
      overflow: hidden;
      font-size: 14px;
      font-weight: 600;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
  }
}

@media (max-width: 991px) {
  .navbar {
    padding: 0 12px;

    .right-menu {
      gap: 2px;
    }

    .avatar-wrapper {
      margin-left: 0;
      padding: 0 5px;

      .user-nickname {
        display: none;
      }
    }
  }
}
</style>
