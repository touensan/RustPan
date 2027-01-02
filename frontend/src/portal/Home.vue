<template>
  <section class="drive-home">
    <aside class="home-rail">
      <nav class="rail-card kind-nav" aria-label="文件类型">
        <router-link class="primary-link rail-upload" :to="{ path: '/upload', query: { quick: '1' } }"><WyIcon :d="iUpload" />快捷上传</router-link>
        <button v-for="item in kinds" :key="item.value" type="button" :class="{ 'is-active': kind === item.value }" :aria-pressed="kind === item.value" @click="selectKind(item.value)"><WyIcon :d="item.icon" /><span>{{ item.label }}</span></button>
      </nav>
      <section class="rail-card rail-about">
        <h2>关于本站</h2>
        <p>提供文件上传、在线预览、公开分享和受控下载。</p>
        <router-link to="/about">了解服务能力与使用规则</router-link>
      </section>
    </aside>

    <section id="public-files" class="drive-files" aria-label="公开文件">
      <div class="drive-panel">
        <header class="drive-head">
          <div><h1>公开文件</h1><p>浏览、预览和下载本站公开分享的文件</p></div>
          <form class="drive-search" role="search" @submit.prevent="search">
            <el-input v-model="keyword" placeholder="搜索文件名称、编号或摘要" clearable maxlength="180" aria-label="搜索公开文件" enterkeyhint="search"><template #prefix><WyIcon :d="iSearch" /></template></el-input>
            <el-button type="primary" native-type="submit" :loading="initialLoading">搜索</el-button>
          </form>
        </header>
        <div class="drive-filters">
          <p class="drive-total">
            <span>{{ total }} {{ t('个文件') }}</span><small v-if="refreshing" class="list-refreshing">正在更新…</small>
            <el-button v-if="keyword || kind !== 'all' || status !== 'all' || sort !== 'latest'" link type="primary" @click="reset">重置</el-button>
          </p>
          <el-select v-model="status" aria-label="检测标签" @change="search"><el-option label="全部检测状态" value="all" /><el-option label="已通过" value="passed" /><el-option label="未通过" value="blocked" /><el-option label="审核中（全部未结案）" value="queued" /></el-select>
          <el-select v-model="sort" aria-label="公开文件排序" @change="search"><el-option label="最近上传" value="latest" /><el-option label="最近30天下载最多" value="recent_downloads" /><el-option label="最早上传" value="oldest" /><el-option label="文件从大到小" value="size_desc" /><el-option label="文件从小到大" value="size_asc" /></el-select>
        </div>
      </div>
      <el-alert v-if="error" :title="error" type="error" :closable="false"><el-button link @click="load">重新加载</el-button></el-alert>
      <div ref="listRef" class="drive-list" :class="{ 'is-refreshing': refreshing }" :aria-busy="loading">
        <div v-if="initialLoading" class="list-skeleton" aria-label="正在加载文件列表">
          <div v-for="index in 8" :key="index" class="skeleton-row"><i /><span /><b /></div>
        </div>
        <article v-for="file in files" :key="file.fileId" class="drive-row">
          <FileTile :name="file.name" :kind="file.kind" :size="44" />
          <div class="drive-name">
            <router-link :to="{ path: `/f/${file.fileId}`, query: route.query }" :title="file.name">{{ file.name }}</router-link>
            <span class="drive-meta"><span class="inline-size">{{ sizeText(file.size) }}</span><span class="inline-time">{{ dateText(file.createdAt).slice(0, 10) }}<i>{{ dateText(file.createdAt).slice(10) }}</i></span><span v-if="file.passwordRequired">需提取码</span><span v-if="file.priceCents > 0">付费下载</span><span class="speed">{{ file.storageProfile?.speedClass === 'high_speed' ? '高速文件' : '普通文件' }}</span><span v-if="file.uploadIp || file.uploadIpLocation" class="file-origin">上传来源：{{ [file.uploadIp, file.uploadIpLocation].filter(Boolean).join(' ') }}</span></span>
            <p v-if="file.contentAllowed === false" class="file-review-reason" :title="file.securitySummary?.description"><strong>{{ file.securitySummary?.storageUnavailable ? '文件不可用：' : file.securitySummary?.issueKind === 'system' ? '检测未完成：' : file.securityStatus === 'blocked' ? '未通过原因：' : '检测说明：' }}</strong>{{ file.securitySummary?.description || '尚未取得审核结论，文件内容暂不可访问。' }}</p>
          </div>
          <span class="drive-size">{{ sizeText(file.size) }}</span>
          <time class="drive-time" :datetime="file.createdAt" title="UTC+8">{{ dateText(file.createdAt) }}</time>
          <el-tag class="drive-status" size="small" :title="file.securitySummary?.description" :type="securityStatusInfo(file.securityStatus).type">{{ t(detectionLabel(file)) }}</el-tag>
          <div class="drive-actions">
            <button class="icon-btn" type="button" :aria-label="t('复制链接')" :title="t('复制链接')" @click="copyDetail(file)"><WyIcon :d="iLink" /></button>
            <router-link class="icon-btn" :to="{ path: `/f/${file.fileId}`, query: route.query }" :aria-label="file.contentAllowed === false ? '查看状态' : t('查看')" :title="file.contentAllowed === false ? '查看状态' : t('查看')"><WyIcon :d="file.contentAllowed === false ? iInfo : iEye" /></router-link>
          </div>
        </article>
        <el-empty v-if="!files.length && !loading" :description="error ? '文件暂时加载失败' : keyword || kind !== 'all' || status !== 'all' ? '没有找到匹配的公开文件' : '暂无公开文件'" :image-size="76" />
      </div>
      <div v-if="total" class="drive-pagination">
        <el-select v-model="pageSize" aria-label="每页显示数量" @change="search"><el-option v-for="size in pageSizes" :key="size" :value="size" :label="`${size} 条/页`" /></el-select><el-pagination v-model:current-page="page" :page-size="pageSize" :total="total" :pager-count="5" layout="prev, pager, next" background @current-change="load" />
        <div v-if="pageCount > 5" class="page-jump"><span>跳至</span><el-input-number v-model="jumpPage" :min="1" :max="pageCount" :controls="false" aria-label="跳转页码" @keyup.enter="jumpToPage" /><el-button @click="jumpToPage">前往</el-button></div>
      </div>
    </section>
  </section>
</template>
<script setup lang="ts">
import { ElMessage } from 'element-plus'
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import FileTile from '@/components/FileTile.vue'
import WyIcon from '@/components/WyIcon.vue'
import { iAudio, iEye, iFile, iGrid, iImage, iInfo, iLink, iSearch, iText, iUpload, iVideo, iZip } from '@/icons/line'
import { dateText, getPublicHome, sizeText, translatePublicText, type PortalSite, type PublicFile } from './api'
import { t } from './i18n'
import { securityStatusInfo } from '@/utils/security-status'
const props = defineProps<{ site?: PortalSite }>()
const route = useRoute(),
  router = useRouter()
watch(
  () => props.site?.site.title,
  (title) => {
    document.title = title || '白云Rust外链网盘'
  },
  { immediate: true },
)
const queryString = (value: unknown, fallback: string) => (typeof value === 'string' ? value : fallback)
const queryNumber = (value: unknown, fallback: number) => {
  const n = Number(value)
  return Number.isInteger(n) && n > 0 ? n : fallback
}
const keyword = ref(queryString(route.query.q, '')),
  kind = ref(queryString(route.query.kind, 'all')),
  status = ref(queryString(route.query.status, 'all')),
  sort = ref(queryString(route.query.sort, 'latest')),
  page = ref(queryNumber(route.query.page, 1)),
  jumpPage = ref(queryNumber(route.query.page, 1)),
  pageSize = ref(Math.min(200, queryNumber(route.query.size, 10))),
  total = ref(0),
  files = ref<PublicFile[]>([]),
  loading = ref(false),
  error = ref(''),
  listRef = ref<HTMLElement>(),
  hasLoaded = ref(false)
const pageSizes = computed(() => [...new Set([10, 20, 50, 100, pageSize.value])].sort((a, b) => a - b))
const pageCount = computed(() => Math.max(1, Math.ceil(total.value / pageSize.value)))
const initialLoading = computed(() => loading.value && !hasLoaded.value && !files.value.length)
const refreshing = computed(() => loading.value && hasLoaded.value)
let version = 0,
  controller: AbortController | undefined
async function load() {
  const current = ++version
  controller?.abort()
  controller = new AbortController()
  loading.value = true
  error.value = ''
  void router.replace({
    query: {
      ...(keyword.value.trim() ? { q: keyword.value.trim() } : {}),
      ...(kind.value !== 'all' ? { kind: kind.value } : {}),
      ...(status.value !== 'all' ? { status: status.value } : {}),
      ...(sort.value !== 'latest' ? { sort: sort.value } : {}),
      ...(page.value !== 1 ? { page: String(page.value) } : {}),
      ...(pageSize.value !== 10 ? { size: String(pageSize.value) } : {}),
    },
  })
  try {
    const data = await getPublicHome(keyword.value.trim(), kind.value, status.value, sort.value, page.value, pageSize.value, controller.signal)
    if (current !== version) return
    const names = await translatePublicText(
      data.rows.map((row) => row.name),
      'file_name',
    )
    files.value = data.rows.map((row, index) => ({
      ...row,
      name: names[index] || row.name,
    }))
    total.value = data.total
    hasLoaded.value = true
    if (!files.value.length && total.value && page.value > 1) {
      page.value = Math.max(1, Math.ceil(total.value / pageSize.value))
      void load()
      return
    }
    await nextTick()
    if (listRef.value && listRef.value.getBoundingClientRect().top < 0) listRef.value.parentElement?.scrollIntoView({ block: 'start' })
  } catch (failure) {
    if (failure instanceof DOMException && failure.name === 'AbortError') return
    if (current === version) {
      error.value = failure instanceof Error ? failure.message : '公开文件加载失败'
    }
  } finally {
    if (current === version) loading.value = false
  }
}
const kinds = [
  { value: 'all', label: '全部类型', icon: iGrid },
  { value: 'image', label: '图片', icon: iImage },
  { value: 'video', label: '视频', icon: iVideo },
  { value: 'audio', label: '音频', icon: iAudio },
  { value: 'document', label: '文档', icon: iText },
  { value: 'archive', label: '压缩包', icon: iZip },
  { value: 'other', label: '其他', icon: iFile },
]
function selectKind(value: string) {
  if (kind.value === value) return
  kind.value = value
  search()
}
function search() {
  page.value = 1
  void load()
}
function jumpToPage() {
  page.value = Math.min(pageCount.value, Math.max(1, Math.trunc(jumpPage.value || 1)))
  jumpPage.value = page.value
  void load()
}
function reset() {
  keyword.value = ''
  kind.value = 'all'
  status.value = 'all'
  sort.value = 'latest'
  pageSize.value = 10
  search()
}
function detectionLabel(file: PublicFile) {
  if (file.securityStatus === 'blocked') return '未通过'
  if (file.securitySummary?.storageUnavailable) return '文件不可用'
  if (['normal', 'approved'].includes(file.securityStatus || '')) return file.securitySummary?.displayStatus || '已通过'
  const queue = file.securitySummary?.queue?.status
  if (queue === 'repair_wait') return file.securitySummary?.displayStatus || '检测暂未完成'
  if (queue === 'retry_wait') return '检测未完成'
  if (queue === 'queued') return '排队中'
  if (queue === 'processing') return '检测中'
  if (file.securityStatus === 'processing') return '待重排'
  if (file.securityStatus === 'pending') return '待入队'
  return securityStatusInfo(file.securityStatus).label
}
async function copyDetail(file: PublicFile) {
  try {
    await navigator.clipboard.writeText(new URL(`/f/${file.fileId}`, location.origin).toString())
    ElMessage.success('文件链接已复制')
  } catch {
    ElMessage.error('复制失败，请打开文件后复制地址')
  }
}
onMounted(() => {
  document.querySelector('meta[name="robots"]')?.setAttribute('content', 'index, follow')
  void load()
})
onBeforeUnmount(() => {
  version++
  controller?.abort()
})
</script>
<style scoped>
.drive-home { display: grid; grid-template-columns: 216px minmax(0, 1fr); gap: 16px; align-items: start; }
.home-rail { position: sticky; top: 16px; display: grid; gap: 14px; }
.rail-card, .drive-panel { border-radius: var(--wy-r-lg); background: var(--wy-surface); box-shadow: var(--wy-shadow); }
.kind-nav { display: grid; gap: 2px; padding: 12px; }
.rail-upload { min-height: 42px; margin-bottom: 10px; padding: 8px 12px; border-radius: 11px; }
.kind-nav button { display: flex; align-items: center; gap: 11px; height: 40px; padding: 0 12px; border: 0; border-radius: 10px; background: transparent; color: var(--wy-regular); font-size: 14px; font-weight: 500; text-align: left; white-space: nowrap; cursor: pointer; }
.kind-nav button .wy-icon { color: var(--wy-muted); }
.kind-nav button:hover { background: var(--wy-soft); color: var(--wy-text); }
.kind-nav button.is-active { background: var(--wy-accent-pick); color: var(--wy-accent-ink); font-weight: 600; }
.kind-nav button.is-active .wy-icon { color: inherit; }
.kind-nav button:focus-visible { outline: 2px solid var(--el-color-primary); }
.rail-about { padding: 18px; }
.rail-about h2 { font-size: 14px; font-weight: 600; }
.rail-about p { margin: 4px 0 8px; color: var(--wy-muted); font-size: 12.5px; line-height: 1.7; }
.rail-about a { font-size: 12.5px; }

.drive-files { display: grid; grid-template-columns: minmax(0, 1fr); gap: 10px; min-width: 0; scroll-margin-top: 16px; }
.drive-panel { padding: 20px 20px 16px; }
.drive-head { display: flex; align-items: center; justify-content: space-between; gap: 24px; padding: 0 2px; }
.drive-head h1 { font-size: 20px; font-weight: 650; }
.drive-head p { margin: 1px 0 0; color: var(--wy-muted); font-size: 13px; line-height: 1.6; }
.drive-search { display: flex; flex: 0 1 420px; gap: 8px; }
.drive-search .wy-icon { font-size: 18px; }
.drive-search :deep(.el-input) { --el-input-height: 38px; }
.drive-search :deep(.el-input__wrapper) { background: var(--wy-soft); box-shadow: none; }
.drive-search :deep(.el-input__wrapper.is-focus) { background: var(--wy-surface); box-shadow: 0 0 0 1.5px var(--el-color-primary) inset; }
#app .drive-search .el-button { height: 38px; padding: 0 20px; }
.drive-filters { display: flex; align-items: center; gap: 8px; margin: 14px 0 0; padding: 0 2px; }
.drive-filters .el-select { width: 142px; }
.drive-filters :deep(.el-select__wrapper) { min-height: 32px; font-size: 13px; }
.drive-total { display: flex; align-items: center; gap: 10px; margin: 0 auto 0 0; color: var(--wy-muted); font-size: 13px; line-height: 1.6; }
.list-refreshing { color: var(--wy-accent-ink); font-size: 13px; }

.drive-list { display: grid; grid-template-columns: minmax(0, 1fr); align-content: start; gap: 10px; min-height: 240px; }
.drive-list.is-refreshing { opacity: .62; }
/* 每个文件一张圆角卡片 */
.drive-row, .skeleton-row, .drive-list > .el-empty, .drive-pagination { border-radius: 16px; background: var(--wy-surface); box-shadow: var(--wy-shadow); }
.drive-row { position: relative; display: grid; grid-template-columns: 44px minmax(0, 1fr) 76px 134px 108px 76px; align-items: center; gap: 0 14px; min-height: 72px; padding: 13px 12px 13px 16px; transition: box-shadow .16s, background .16s; }
.drive-row:hover { box-shadow: 0 1px 3px rgba(20, 24, 31, .05), 0 8px 24px rgba(20, 24, 31, .08); }
:global(html.dark .drive-row:hover) { background: #1f242b; }
.drive-name { min-width: 0; }
.drive-name a { display: block; overflow: hidden; color: var(--wy-text); font-size: 14.5px; font-weight: 600; line-height: 22px; text-overflow: ellipsis; white-space: nowrap; }
/* 整行都能点开详情，右侧按钮单独在上层 */
.drive-name a::after { content: ''; position: absolute; inset: 0; border-radius: inherit; }
.drive-name a:hover { text-decoration: none; }
.drive-name a:focus-visible { outline: none; }
.drive-name a:focus-visible::after { outline: 2px solid var(--el-color-primary); outline-offset: -2px; }
.drive-row:hover .drive-name a { color: var(--wy-accent-ink); }
.drive-meta { display: block; overflow: hidden; color: var(--wy-muted); font-size: 12.5px; line-height: 19px; text-overflow: ellipsis; white-space: nowrap; }
.drive-meta > span + span::before { content: '·'; margin: 0 6px; color: var(--el-text-color-placeholder); }
.drive-meta .inline-size, .drive-meta .inline-time { display: none; }
.drive-meta .inline-time i { font-style: normal; }
.drive-meta .inline-time + span::before { content: none; }
.drive-size, .drive-time { color: var(--wy-muted); font-size: 13px; white-space: nowrap; }
.drive-status { justify-self: start; max-width: 100%; overflow: hidden; }
.drive-status :deep(.el-tag__content) { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.drive-actions { position: relative; z-index: 1; display: flex; justify-content: flex-end; gap: 2px; }
.file-review-reason { display: -webkit-box; margin: 3px 0 0; overflow: hidden; color: var(--wy-muted); font-size: 12.5px; line-height: 1.55; overflow-wrap: anywhere; -webkit-box-orient: vertical; -webkit-line-clamp: 2; }
.file-review-reason strong { color: var(--wy-regular); font-weight: 600; }
.drive-pagination { display: flex; align-items: center; justify-content: flex-end; flex-wrap: wrap; gap: 10px; padding: 11px 14px 11px 16px; }
.drive-pagination > .el-select { width: 104px; margin-right: auto; }
.drive-pagination :deep(.el-select__wrapper) { min-height: 32px; }
.page-jump { display: flex; align-items: center; gap: 8px; color: var(--wy-muted); font-size: 13px; }
.page-jump :deep(.el-input-number) { width: 58px; }
.page-jump :deep(.el-input) { --el-input-height: 32px; }
.page-jump :deep(.el-input__inner) { text-align: center; }
#app .page-jump .el-button { height: 32px; padding: 0 12px; }

.list-skeleton { display: grid; gap: 10px; }
.skeleton-row { display: grid; grid-template-columns: 44px minmax(110px, 1fr) 72px; align-items: center; gap: 14px; min-height: 72px; padding: 0 16px; }
.skeleton-row i, .skeleton-row span, .skeleton-row b { display: block; height: 12px; border-radius: 999px; background: var(--wy-soft-strong); animation: skeleton-pulse 1.1s ease-in-out infinite alternate; }
.skeleton-row i { width: 44px; height: 44px; border-radius: 12px; }
.skeleton-row span { width: min(72%, 360px); }
@keyframes skeleton-pulse { to { opacity: .45; } }
@media (prefers-reduced-motion: reduce) { .skeleton-row i, .skeleton-row span, .skeleton-row b { animation: none; } }

@media (max-width: 1160px) {
  .drive-row { grid-template-columns: 44px minmax(0, 1fr) 72px 108px 76px; }
  .drive-time { display: none; }
  .drive-meta .inline-time { display: inline; }
  .drive-meta .inline-time::before { content: none; }
  .drive-meta .inline-time + span::before { content: '·'; }
}
@media (max-width: 960px) {
  .drive-home { grid-template-columns: minmax(0, 1fr); gap: 12px; }
  .home-rail { position: static; display: contents; }
  .kind-nav { order: 0; display: flex; gap: 4px; padding: 8px; overflow-x: auto; scrollbar-width: none; }
  .kind-nav::-webkit-scrollbar { display: none; }
  .kind-nav button { flex: 0 0 auto; gap: 7px; height: 38px; padding: 0 12px; }
  .rail-upload { flex: 0 0 auto; min-height: 38px; margin: 0 4px 0 0; padding: 0 14px; }
  .drive-files { order: 1; }
  .rail-about { order: 2; }
}
@media (max-width: 760px) {
  .rail-card, .drive-panel { border-radius: 16px; }
  .drive-panel { padding: 14px 14px 12px; }
  .drive-head { display: block; padding: 0; }
  .drive-head h1 { font-size: 19px; }
  .drive-search { margin-top: 12px; }
  .drive-search :deep(.el-input) { --el-input-height: 40px; }
  #app .drive-search .el-button { height: 40px; padding: 0 16px; }
  .drive-filters { flex-wrap: wrap; margin: 12px 0 0; padding: 0; }
  .drive-filters .el-select { flex: 1; width: auto; min-width: 0; }
  .drive-total { order: 2; width: 100%; margin: 2px 0 0; }
  .drive-list { min-height: 0; }
  .drive-row, .skeleton-row { padding: 13px 8px 13px 14px; }
  .drive-row { grid-template-columns: 44px minmax(0, 1fr) 34px; align-items: start; gap: 0 12px; min-height: 0; }
  .drive-row:hover { box-shadow: var(--wy-shadow); }
  .drive-name a { display: -webkit-box; white-space: normal; overflow-wrap: anywhere; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-height: 21px; }
  /* 按项换行；每行开头的分隔点藏在左侧裁掉 */
  .drive-name { overflow: hidden; }
  .drive-meta { margin-left: -16px; white-space: normal; }
  .drive-meta > span, .drive-meta .inline-size, .drive-meta .inline-time { display: inline-block; }
  .drive-meta > span::before, .drive-meta > span + span::before, .drive-meta .inline-time::before { content: '·'; display: inline-block; width: 16px; margin: 0; text-align: center; }
  .drive-meta .inline-time i { display: none; }
  .drive-meta .file-origin { display: none; }
  .drive-size { display: none; }
  .drive-status { grid-column: 2; margin-top: 7px; }
  .drive-actions { grid-column: 3; grid-row: 1; }
  .drive-actions a { display: none; }
  .drive-pagination { justify-content: center; padding: 10px 12px; }
  .drive-pagination > .el-select { margin: 0; }
  .page-jump { justify-content: center; width: 100%; }
}
</style>
