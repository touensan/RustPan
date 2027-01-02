<template>
  <section class="app-main">
    <header v-if="autoTitle" class="auto-heading page-heading"><h1>{{ autoTitle }}</h1></header>
    <router-view v-slot="{ Component, route }">
      <transition name="fade-transform" mode="out-in">
        <keep-alive :include="tagsViewStore.cachedViews">
          <component v-if="!route.meta.link" :is="Component" :key="route.path"/>
        </keep-alive>
      </transition>
    </router-view>
    <iframe-toggle />
    <copyright />
  </section>
</template>

<script setup lang="ts">
import copyright from "./Copyright/index.vue"
import iframeToggle from "./IframeToggle/index.vue"
import useTagsViewStore from '@/store/modules/tagsView'

const route = useRoute()
const tagsViewStore = useTagsViewStore()

// 系统、监控和工具类页面本身没有标题，这里统一补上；已有标题的页面不重复。
const ownHeading = ['/monitor/server']
const autoTitle = computed(() => {
  if (!/^\/(system|monitor|tool)\//.test(route.path) || route.meta.link || ownHeading.includes(route.path)) return ''
  return String(route.meta.title || '')
})

onMounted(() => {
  addIframe()
})

watchEffect(() => {
  addIframe()
})

function addIframe(): void {
  if (route.meta.link) {
    useTagsViewStore().addIframeView(route)
  }
}
</script>

<style lang="scss" scoped>
.app-main {
  --app-top: var(--wy-header);
  position: relative;
  width: 100%;
  min-height: calc(100vh - var(--app-top));
  overflow: hidden;
}

.hasTagsView .app-main {
  --app-top: calc(var(--wy-header) + 46px);
}

.fixed-header + .app-main {
  height: calc(100vh - var(--app-top));
  min-height: 0;
  margin-top: var(--app-top);
  overflow-y: auto;
  scrollbar-gutter: auto;
}

.app-main:has(.copyright) {
  padding-bottom: 36px;
}

.auto-heading {
  width: 100%;
  max-width: 1680px;
  margin: 0 auto;
  padding: 20px 24px 0;
}

.auto-heading + :deep(.app-container) {
  padding-top: 14px;
}

/* 移动端fixed-header优化 */
@media screen and (max-width: 991px) {
  .auto-heading {
    padding: 16px 16px 0;
  }

  .fixed-header + .app-main {
    padding-bottom: 60px;
    padding-bottom: max(60px, calc(env(safe-area-inset-bottom) + 40px + var(--wy-tabbar, 0px)));
    overscroll-behavior-y: none;
  }
}

@supports (-webkit-touch-callout: none) {
  @media screen and (max-width: 991px) {
    .fixed-header + .app-main {
      height: calc(100svh - var(--app-top));
      height: calc(100dvh - var(--app-top));
      padding-bottom: 17px;
      padding-bottom: max(17px, calc(env(safe-area-inset-bottom) + 10px + var(--wy-tabbar, 0px)));
    }
  }
}
</style>
