<template>
  <div class="header-search">
    <button class="search-trigger" :class="{ 'is-compact': compact }" type="button" aria-label="搜索菜单" @click.stop="click"><WyIcon :d="iSearch" /><span v-if="!compact">搜索菜单</span></button>
    <el-dialog
      v-model="show"
      width="600"
      @close="close"
      @opened="onDialogOpened"
      :show-close="false"
      append-to-body
    >
      <el-input
        v-model="search"
        ref="headerSearchSelectRef"
        size="large"
        @input="querySearch"
        prefix-icon="Search"
        placeholder="菜单搜索，支持标题、URL模糊查询"
        clearable
        @keyup.enter="selectActiveResult"
        @keydown.up.prevent="navigateResult('up')"
        @keydown.down.prevent="navigateResult('down')"
      >
      </el-input>

      <div class="result-count" v-if="search && options.length > 0">
        找到 <strong>{{ options.length }}</strong> 个结果
      </div>

      <div class="result-wrap">
        <el-scrollbar>

          <template v-if="options.length > 0">
            <div
              class="search-item"
              tabindex="1"
              v-for="(item, index) in options"
              :key="item.path"
              :class="{ 'is-active': index === activeIndex }"
              :style="activeStyle(index)"
              @mouseenter="activeIndex = index"
              @mouseleave="activeIndex = -1"
            >
              <div class="left">
                <NavIcon class="menu-icon" :name="item.icon" :title="item.title[item.title.length - 1]" />
              </div>
              <div class="search-info" @click="change(item)">
                <div class="menu-title" v-html="highlightText(item.title.join(' / '))"></div>
                <div class="menu-path" v-html="highlightText(item.path)"></div>
              </div>
              <svg-icon icon-class="enter" v-show="index === activeIndex" />
            </div>
          </template>

          <div class="empty-state" v-else-if="search && options.length === 0">
            <el-icon class="empty-icon"><Search /></el-icon>
            <p class="empty-text">未找到 "<strong>{{ search }}</strong>" 相关菜单</p>
            <p class="empty-tip">试试其他关键词或路径</p>
          </div>

        </el-scrollbar>
      </div>

      <div class="search-footer">
        <span class="shortcut-item">
          <kbd>↑</kbd><kbd>↓</kbd> 切换
        </span>
        <span class="shortcut-item">
          <kbd>↵</kbd> 选择
        </span>
        <span class="shortcut-item">
          <kbd>Esc</kbd> 关闭
        </span>
      </div>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import Fuse from 'fuse.js'
import NavIcon from '@/components/NavIcon.vue'
import WyIcon from '@/components/WyIcon.vue'
import { iSearch } from '@/icons/line'
import { getNormalPath } from '@/utils/ruoyi'
import { isHttp } from '@/utils/validate'
import usePermissionStore from '@/store/modules/permission'

defineProps<{ compact?: boolean }>()

interface SearchItem {
  path: string
  title: string[]
  icon: string
  query?: string
}

const search = ref<string>('')
const options = ref<SearchItem[]>([])
const searchPool = ref<SearchItem[]>([])
const activeIndex = ref<number>(-1)
const show = ref<boolean>(false)
const fuse = ref<Fuse<SearchItem> | undefined>(undefined)
const headerSearchSelectRef = ref<any>(null)
const router = useRouter()
const routes = computed(() => usePermissionStore().defaultRoutes)

function click(): void {
  show.value = !show.value
  if (show.value) {
    options.value = searchPool.value
  }
}

function onDialogOpened(): void {
  nextTick(() => {
    headerSearchSelectRef.value && headerSearchSelectRef.value.focus()
  })
}

function close(): void {
  headerSearchSelectRef.value && headerSearchSelectRef.value.blur()
  search.value = ''
  options.value = searchPool.value
  show.value = false
  activeIndex.value = -1
}

function change(val: SearchItem): void {
  const p = val.path
  const query = val.query
  if (isHttp(p)) {
    // http(s):// 路径新窗口打开
    const pindex = p.indexOf("http")
    window.open(p.substr(pindex, p.length), "_blank")
  } else {
    if (query) {
      router.push({ path: p, query: JSON.parse(query) })
    } else {
      router.push(p)
    }
  }
  search.value = ''
  options.value = searchPool.value
  nextTick(() => {
    show.value = false
  })
}

function initFuse(list: SearchItem[]): void {
  fuse.value = new Fuse(list, {
    shouldSort: true,
    threshold: 0.2,
    minMatchCharLength: 1,
    keys: ['title', 'path']
  })
}

function generateRoutes(routes: any, basePath = '', prefixTitle: string[] = []): SearchItem[] {
  let res: SearchItem[] = []
  for (const r of routes) {
    if (r.hidden) { continue }
    const p = r.path.length > 0 && r.path[0] === '/' ? r.path : '/' + r.path
    const data: SearchItem = {
      path: !isHttp(r.path) ? getNormalPath(basePath + p) : r.path,
      title: [...prefixTitle],
      icon: ''
    }
    if (r.meta && r.meta.title) {
      data.title = [...data.title, r.meta.title as string]
      data.icon = (r.meta.icon as string) || ''
      if (r.redirect !== "noRedirect") {
        res.push(data)
      }
    }
    if (r.query) {
      data.query = r.query
    }
    if (r.children) {
      const tempRoutes = generateRoutes(r.children, data.path, data.title)
      if (tempRoutes.length >= 1) {
        res = [...res, ...tempRoutes]
      }
    }
  }
  return res
}

function querySearch(query: string): void {
  activeIndex.value = -1
  if (query !== '') {
    const q = query.toLowerCase()
    const pathMatches = searchPool.value.filter((item: SearchItem) =>
      item.path.toLowerCase().includes(q)
    )
    const fuseMatches = (fuse.value?.search(query) ?? []).map((item: any) => item.item as SearchItem)
    const merged: SearchItem[] = [...pathMatches]
    fuseMatches.forEach((item: SearchItem) => {
      if (!merged.find((m: SearchItem) => m.path === item.path)) {
        merged.push(item)
      }
    })
    options.value = merged
  } else {
    options.value = searchPool.value
  }
}

function activeStyle(index: number): Record<string, string> {
  if (index !== activeIndex.value) return {}
  return {
    "background-color": 'var(--wy-soft-strong)'
  }
}

function navigateResult(direction: 'up' | 'down'): void {
  if (direction === "up") {
    activeIndex.value = activeIndex.value <= 0 ? options.value.length - 1 : activeIndex.value - 1
  } else if (direction === "down") {
    activeIndex.value = activeIndex.value >= options.value.length - 1 ? 0 : activeIndex.value + 1
  }
}

function selectActiveResult(): void {
  if (options.value.length > 0 && activeIndex.value >= 0) {
    change(options.value[activeIndex.value])
  }
}

function highlightText(text: string): string {
  if (!text) return ''
  if (!search.value) return text
  const keyword = escapeRegExp(search.value)
  const reg = new RegExp(`(${keyword})`, 'gi')
  return text.replace(reg, '<span class="highlight">$1</span>')
}

function escapeRegExp(str: string): string {
  return str.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
}

onMounted(() => {
  searchPool.value = generateRoutes(routes.value)
})

watch(searchPool, (list: SearchItem[]) => {
  initFuse(list)
})
</script>

<style lang='scss' scoped>
.search-trigger {
  display: inline-flex;
  align-items: center;
  gap: 9px;
  width: 220px;
  height: 36px;
  margin-right: 8px;
  padding: 0 12px;
  border: 0;
  border-radius: 10px;
  background: var(--wy-soft);
  color: var(--wy-muted);
  font: inherit;
  font-size: 13px;
  cursor: pointer;

  &:hover { background: var(--wy-soft-strong); color: var(--wy-text); }
  &:focus-visible { outline: 2px solid var(--el-color-primary); }
  &.is-compact { width: 36px; padding: 0; justify-content: center; }
}

@media (max-width: 1180px) {
  .search-trigger { width: 140px; }
}

:deep(.el-dialog__header) {
  padding: 0 !important;
}

:deep(.highlight) {
  color: var(--wy-accent-ink);
  font-weight: 700;
}

.result-count {
  padding: 12px 4px 0;
  color: var(--wy-muted);
  font-size: 13px;

  strong {
    color: var(--wy-text);
  }
}

.result-wrap {
  height: 300px;
  margin: 12px 0 4px;

  .search-item {
    display: flex;
    align-items: center;
    gap: 12px;
    height: 50px;
    padding: 0 12px;
    border-radius: 10px;
    cursor: pointer;

    .menu-icon {
      width: 18px;
      height: 18px;
      color: var(--wy-muted);
    }

    .search-info {
      flex: 1;
      overflow: hidden;
    }

    .menu-title,
    .menu-path {
      height: 20px;
      overflow: hidden;
      font-size: 14px;
      line-height: 20px;
      text-overflow: ellipsis;
      white-space: nowrap;
    }

    .menu-path {
      color: var(--wy-muted);
      font-size: 12px;
    }
  }

  .empty-state {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    height: 280px;
    color: var(--wy-muted);

    .empty-icon {
      margin-bottom: 12px;
      font-size: 36px;
    }

    .empty-text {
      margin: 0 0 6px;
      font-size: 14px;
    }

    .empty-tip {
      margin: 0;
      font-size: 13px;
    }
  }
}

.search-footer {
  display: flex;
  align-items: center;
  gap: 24px;
  padding-top: 12px;
  color: var(--wy-muted);
  font-size: 12px;

  .shortcut-item {
    display: flex;
    align-items: center;
    gap: 5px;
  }

  kbd {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 22px;
    height: 22px;
    padding: 0 6px;
    border-radius: 6px;
    background: var(--wy-soft-strong);
    color: var(--wy-regular);
    font-family: inherit;
    font-size: 12px;
    line-height: 1;
  }
}
</style>
