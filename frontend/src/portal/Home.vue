<template>
  <section class="drive-home">
    <header class="drive-heading">
      <div>
        <h1>公开文件</h1>
        <span>浏览、预览和下载本站公开分享的文件</span>
      </div>
    </header>
    <div class="home-layout">
      <section id="public-files" class="drive-files" aria-label="公开文件">
        <header class="drive-files-heading">
          <h2>文件列表</h2>
          <span>{{ total }} {{ t('个文件') }}<small v-if="refreshing" class="list-refreshing">正在更新…</small></span>
        </header>
        <el-form class="drive-search" @submit.prevent="search">
          <el-input v-model="keyword" placeholder="搜索文件名称、编号或摘要" clearable maxlength="180" :prefix-icon="Search" aria-label="搜索公开文件" />
          <el-select v-model="kind" aria-label="文件类型" @change="search"><el-option label="全部类型" value="all" /><el-option label="图片" value="image" /><el-option label="视频" value="video" /><el-option label="音频" value="audio" /><el-option label="文档" value="document" /><el-option label="压缩包" value="archive" /><el-option label="其他" value="other" /></el-select>
          <el-select v-model="status" aria-label="检测标签" @change="search"><el-option label="全部检测状态" value="all" /><el-option label="已通过" value="passed" /><el-option label="未通过" value="blocked" /><el-option label="审核中（全部未结案）" value="queued" /></el-select>
          <el-select v-model="sort" aria-label="公开文件排序" @change="search"><el-option label="最近上传" value="latest" /><el-option label="最近30天下载最多" value="recent_downloads" /><el-option label="最早上传" value="oldest" /><el-option label="文件从大到小" value="size_desc" /><el-option label="文件从小到大" value="size_asc" /></el-select>
          <el-button type="primary" native-type="submit" :loading="initialLoading">搜索</el-button><el-button @click="reset">重置</el-button>
        </el-form>
        <el-alert v-if="error" :title="error" type="error" :closable="false"><el-button link @click="load">重新加载</el-button></el-alert>
        <div class="drive-columns" aria-hidden="true"><span>文件名称</span><span>大小</span><span>检测状态</span><span>上传时间</span><span>操作</span></div>
        <div ref="listRef" class="drive-list" :class="{ 'is-refreshing': refreshing }" :aria-busy="loading">
          <div v-if="initialLoading" class="list-skeleton" aria-label="正在加载文件列表">
            <div v-for="index in 7" :key="index" class="skeleton-row"><i /><span /><b /></div>
          </div>
          <article v-for="file in files" :key="file.fileId" class="drive-row">
            <div class="drive-name">
              <el-icon class="drive-icon" :class="`kind-${file.kind}`"><component :is="fileIcon(file.kind)" /></el-icon>
              <div>
                <router-link :to="{ path: `/f/${file.fileId}`, query: route.query }" :title="file.name">{{ file.name }}</router-link
                ><span class="drive-restrictions"><span v-if="file.passwordRequired">需提取码</span><span v-if="file.priceCents > 0">付费下载</span><span>{{ file.storageProfile?.speedClass === 'high_speed' ? '高速文件' : '普通文件' }}</span></span                ><small v-if="file.uploadIp || file.uploadIpLocation" class="file-origin">上传来源：{{ [file.uploadIp, file.uploadIpLocation].filter(Boolean).join(' · ') }}</small>
                <p v-if="file.contentAllowed === false" class="file-review-reason" :title="file.securitySummary?.description"><strong>{{ file.securitySummary?.storageUnavailable ? '文件不可用：' : file.securitySummary?.issueKind === 'system' ? '检测未完成：' : file.securityStatus === 'blocked' ? '未通过原因：' : '检测说明：' }}</strong>{{ file.securitySummary?.description || '尚未取得审核结论，文件内容暂不可访问。' }}</p>
              </div>
            </div>
            <span class="drive-size">{{ sizeText(file.size) }}</span>
                <el-tag class="drive-status" size="small" effect="plain" :title="file.securitySummary?.description" :type="securityStatusInfo(file.securityStatus).type">{{ t(detectionLabel(file)) }}</el-tag>
            <time class="drive-time" :datetime="file.createdAt"
              ><span>{{ dateText(file.createdAt) }}</span
              ><small>UTC+8</small></time
            >
            <div class="drive-actions">
              <router-link :to="{ path: `/f/${file.fileId}`, query: route.query }">{{ file.contentAllowed === false ? '查看状态' : t('查看') }}</router-link
              ><el-button link @click="copyDetail(file)">{{ t('复制链接') }}</el-button>
            </div>
          </article>
          <el-empty v-if="!files.length && !loading" :description="error ? '文件暂时加载失败' : keyword || kind !== 'all' || status !== 'all' ? '没有找到匹配的公开文件' : '暂无公开文件'" :image-size="76" />
        </div>
        <div class="drive-pagination">
          <el-select v-model="pageSize" aria-label="每页显示数量" @change="search"><el-option v-for="size in pageSizes" :key="size" :value="size" :label="`${size} 条/页`" /></el-select><el-pagination v-model:current-page="page" :page-size="pageSize" :total="total" :pager-count="5" layout="prev, pager, next, jumper" background @current-change="load" />
          <div class="mobile-page-jump"><span>跳至</span><el-input-number v-model="jumpPage" :min="1" :max="pageCount" :controls="false" aria-label="跳转页码" @keyup.enter="jumpToPage" /><el-button @click="jumpToPage">前往</el-button></div>
        </div>
      </section>
      <aside class="home-sidebar">
        <section class="side-card quick-upload">
          <div class="side-icon">
            <el-icon><UploadFilled /></el-icon>
          </div>
          <h2>快捷上传</h2>
          <p>上传文件后即可复制分享链接。需要限制下载时，请设置提取码。</p>
          <router-link class="side-primary" :to="{ path: '/upload', query: { quick: '1' } }"
            ><el-icon><Upload /></el-icon>快捷上传</router-link
          >
        </section>
        <section class="side-card disclaimer">
          <h2>关于本站</h2>
          <p>白云Rust外链网盘提供分片上传、在线预览、安全检测、公开分享和受控下载等专业文件服务。</p>
          <router-link to="/about">了解服务能力与使用规则</router-link>
        </section>
      </aside>
    </div>
  </section>
</template>
<script setup lang="ts">
import { ElMessage } from 'element-plus'
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { Document, Files, Headset, Picture, Search, Upload, UploadFilled, VideoCamera } from '@element-plus/icons-vue'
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
    if (listRef.value) listRef.value.scrollTop = 0
  } catch (failure) {
    if (failure instanceof DOMException && failure.name === 'AbortError') return
    if (current === version) {
      error.value = failure instanceof Error ? failure.message : '公开文件加载失败'
    }
  } finally {
    if (current === version) loading.value = false
  }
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
function fileIcon(kind?: string) {
  return (
    (
      {
        image: Picture,
        video: VideoCamera,
        audio: Headset,
        archive: Files,
      } as Record<string, typeof Document>
    )[kind || ''] || Document
  )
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
.drive-heading {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 14px;
  margin-bottom: 13px;
}
.drive-heading h1 {
  font-size: 22px;
  margin: 0 0 3px;
  font-weight: 650;
}
.drive-heading span,
.drive-files-heading > span {
  font-size: 12px;
  color: var(--portal-muted);
}
.home-layout {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 270px;
  gap: 14px;
  align-items: start;
}
.drive-files {
  background: var(--portal-surface);
  border: 1px solid var(--portal-border);
  border-radius: 12px;
  overflow: hidden;
}
.drive-files-heading {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 14px;
  padding: 13px 16px;
  border-bottom: 1px solid var(--portal-border);
}
.drive-files-heading h2 {
  font-size: 15px;
  margin: 0;
}
.list-refreshing {
  margin-left: 8px;
  color: var(--el-color-primary);
  font-size: 11px;
  font-weight: 500;
}
.drive-search {
  display: grid;
  grid-template-columns: minmax(180px, 1fr) 116px 146px 170px auto auto;
  gap: 7px;
  padding: 10px 12px;
}
.drive-search .el-button + .el-button {
  margin: 0;
}
.drive-columns,
.drive-row {
  display: grid;
  grid-template-columns: minmax(180px, 1fr) 70px 82px 142px 90px;
  align-items: center;
  gap: 10px;
  padding: 0 12px;
}
.team-contact {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 112px;
  align-items: center;
  gap: 12px;
}
.team-contact img {
  display: block;
  width: 112px;
  height: 112px;
  padding: 5px;
  border: 1px solid var(--portal-border);
  border-radius: 10px;
  background: #fff;
}
.drive-columns {
  height: 32px;
  font-size: 11px;
  color: var(--portal-muted);
  background: var(--el-fill-color-light);
}
.drive-list {
  height: min(520px, calc(100vh - 300px));
  min-height: 310px;
  overflow-y: auto;
  overscroll-behavior: contain;
  scrollbar-gutter: stable;
}
.drive-list.is-refreshing::before {
  content: '';
  position: sticky;
  z-index: 2;
  top: 0;
  display: block;
  height: 2px;
  margin-bottom: -2px;
  background: linear-gradient(90deg, transparent, var(--el-color-primary), transparent);
  background-size: 45% 100%;
  animation: list-progress 0.9s ease-in-out infinite;
}
.list-skeleton {
  padding: 2px 12px;
}
.skeleton-row {
  min-height: 66px;
  display: grid;
  grid-template-columns: 28px minmax(110px, 1fr) 72px;
  align-items: center;
  gap: 12px;
  border-bottom: 1px solid var(--el-border-color-lighter);
}
.skeleton-row i,
.skeleton-row span,
.skeleton-row b {
  display: block;
  height: 12px;
  border-radius: 999px;
  background: linear-gradient(90deg, var(--el-fill-color) 25%, var(--el-fill-color-light) 45%, var(--el-fill-color) 65%);
  background-size: 260% 100%;
  animation: skeleton-pulse 1.15s ease-in-out infinite;
}
.skeleton-row i { width: 28px; height: 28px; border-radius: 8px; }
.skeleton-row span { width: min(72%, 360px); }
.skeleton-row b { width: 72px; }
@keyframes skeleton-pulse { to { background-position: -180% 0; } }
@keyframes list-progress { 0% { background-position: -80% 0; } 100% { background-position: 180% 0; } }
@media (prefers-reduced-motion: reduce) {
  .skeleton-row i, .skeleton-row span, .skeleton-row b, .drive-list.is-refreshing::before { animation: none; }
}
.drive-row {
  min-height: 52px;
  border-bottom: 1px solid var(--el-border-color-lighter);
  font-size: 12px;
  padding-top: 7px;
  padding-bottom: 7px;
}
.drive-row:hover {
  background: var(--el-fill-color-light);
}
.drive-name {
  display: flex;
  align-items: center;
  gap: 9px;
  min-width: 0;
}
.drive-name > div {
  min-width: 0;
}
.drive-name a {
  display: block;
  color: var(--portal-text);
  font-weight: 500;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  line-height: 20px;
}
.drive-icon {
  font-size: 22px;
  color: #6795e9;
  flex-shrink: 0;
}
.kind-image {
  color: #50ad8f;
}
.kind-video {
  color: #9a7bd4;
}
.kind-audio {
  color: #e5a04d;
}
.drive-restrictions {
  display: flex;
  gap: 7px;
  color: var(--portal-muted);
  font-size: 10px;
  line-height: 15px;
}
.drive-size,
.drive-time {
  color: var(--portal-muted);
  font-size: 11px;
}
.drive-status {
  justify-self: start;
  min-width: 0;
  max-width: 100%;
  overflow: hidden;
}
.drive-status :deep(.el-tag__content) {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.drive-actions {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 8px;
  white-space: nowrap;
}
.drive-actions .el-button {
  margin: 0;
  font-size: 11px;
}
.drive-pagination {
  display: flex;
  justify-content: flex-end;
  align-items: center;
  gap: 8px;
  padding: 10px 12px;
  border-top: 1px solid var(--portal-border);
}
.drive-pagination > .el-select {
  width: 96px;
}
.mobile-page-jump {
  display: none;
}
.home-sidebar {
  display: grid;
  gap: 11px;
  position: sticky;
  top: 76px;
}
.side-card {
  background: var(--portal-surface);
  border: 1px solid var(--portal-border);
  border-radius: 12px;
  padding: 16px;
  box-shadow: 0 8px 22px rgba(54, 92, 135, 0.06);
}
.side-card h2 {
  font-size: 16px;
  margin: 0 0 7px;
}
.side-card p {
  font-size: 12px;
  line-height: 1.65;
  color: var(--portal-muted);
  margin: 0 0 9px;
}
.side-icon {
  width: 38px;
  height: 38px;
  border-radius: 10px;
  display: grid;
  place-items: center;
  background: var(--el-color-primary-light-9);
  color: var(--el-color-primary);
  font-size: 20px;
  margin-bottom: 10px;
}
.side-primary {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 7px;
  height: 36px;
  border-radius: 8px;
  background: var(--el-color-primary);
  color: #fff;
  font-size: 13px;
  font-weight: 650;
  margin-top: 12px;
}
.contact-muted {
  display: block;
  color: var(--portal-muted);
  font-size: 11px;
  line-height: 1.55;
}
.disclaimer .el-button {
  padding: 0;
}
.storage-note {
  background: linear-gradient(145deg, var(--portal-surface), var(--el-fill-color-light));
}
.storage-banner {
  margin-bottom: 14px;
  padding: 15px 18px;
  border: 1px solid var(--el-color-primary-light-5);
  border-radius: 13px;
  background: linear-gradient(135deg, var(--el-color-primary-light-9), var(--portal-surface) 72%);
  box-shadow: 0 8px 24px rgba(37, 110, 190, 0.09);
}
.storage-banner-copy {
  display: flex;
  align-items: end;
  justify-content: space-between;
  gap: 16px;
}
.storage-banner h2 {
  font-size: 17px;
  margin: 2px 0 0;
}
.storage-banner-copy > strong {
  font-size: 22px;
  color: var(--el-color-primary);
}
.storage-kicker {
  font-size: 11px;
  font-weight: 700;
  color: var(--el-color-primary);
}
.storage-progress {
  height: 10px;
  margin: 11px 0 10px;
  border-radius: 999px;
  background: var(--el-fill-color-darker);
  overflow: hidden;
}
.storage-progress > span {
  display: block;
  height: 100%;
  min-width: 2px;
  border-radius: inherit;
  background: linear-gradient(90deg, var(--el-color-primary), var(--el-color-success));
  transition: width 0.3s ease;
}
.storage-banner > p {
  margin: 0;
  color: var(--portal-text);
  font-size: 12px;
  line-height: 1.6;
}
.storage-banner .pool-meter {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 8px;
  margin: 11px 0 0;
}
.storage-banner .pool-meter span {
  padding: 8px 10px;
  border-radius: 8px;
  background: color-mix(in srgb, var(--portal-surface) 78%, transparent);
  font-size: 11px;
  color: var(--portal-muted);
}
.storage-banner .pool-meter b {
  display: block;
  margin-bottom: 2px;
  color: var(--portal-text);
  font-size: 11px;
}
.drive-columns,
.drive-row {
  grid-template-columns:
    minmax(180px, 1fr) 70px 88px minmax(148px, 160px)
    minmax(118px, auto);
  gap: 12px;
}
.drive-time {
  display: flex;
  flex-direction: column;
  gap: 2px;
  white-space: nowrap;
}
.drive-time small {
  font-size: 9px;
  line-height: 1;
  color: var(--portal-muted);
  opacity: 0.8;
  letter-spacing: 0.04em;
}
@media (max-width: 1100px) {
  .home-layout {
    grid-template-columns: 1fr;
  }
  .home-sidebar {
    position: static;
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  .storage-note {
    grid-column: 1/-1;
  }
  .drive-search {
    grid-template-columns: minmax(180px, 1fr) 120px 146px 170px auto auto;
  }
}
@media (max-width: 760px) {
  .home-layout, .drive-files, .drive-search, .drive-row { min-width: 0; }
  .drive-heading {
    margin-bottom: 12px;
  }
  .drive-heading h1 {
    font-size: 20px;
  }
  .storage-banner {
    padding: 14px;
    margin-bottom: 12px;
  }
  .storage-banner .pool-meter {
    grid-template-columns: 1fr 1fr;
  }
  .home-sidebar {
    grid-template-columns: 1fr;
  }
  .team-contact {
    grid-template-columns: minmax(0, 1fr) 104px;
  }
  .team-contact img {
    width: 104px;
    height: 104px;
  }
  .drive-search {
    padding: 12px;
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  .drive-search > * { min-width: 0; width: 100%; }
  .drive-search > .el-input {
    grid-column: 1/-1;
  }
  .drive-columns {
    display: none;
  }
  .drive-list {
    height: clamp(280px, 58dvh, 560px);
  }
  .drive-row {
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 6px 8px;
    padding: 10px 12px;
  }
  .drive-name {
    grid-column: 1/-1;
  }
  .drive-name a {
    white-space: normal;
    overflow-wrap: anywhere;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
  }
  .drive-size {
    grid-column: 1;
    margin-left: 32px;
  }
  .drive-status {
    grid-column: 2;
    grid-row: 2;
  }
  .drive-time {
    grid-column: 1;
    grid-row: 3;
    margin-left: 32px;
    min-width: 0;
    white-space: normal;
  }
  .drive-actions {
    grid-column: 2;
    grid-row: 3;
    justify-content: flex-end;
  }
  .drive-actions a, .drive-actions .el-button { font-size: 11px; }
  .drive-pagination {
    padding: 12px 8px;
    flex-wrap: wrap;
    justify-content: center;
  }
  .drive-pagination :deep(.el-pagination__jump) {
    display: none;
  }
  .mobile-page-jump {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 7px;
    width: 100%;
    font-size: 12px;
    color: var(--portal-muted);
  }
  .mobile-page-jump :deep(.el-input-number) {
    width: 74px;
  }
  .mobile-page-jump :deep(.el-input__inner) {
    text-align: center;
  }
}
.drive-restrictions {
  flex-wrap: wrap;
}
.drive-restrictions span {
  padding: 0 4px;
  border-radius: 4px;
  background: var(--el-fill-color);
}
.file-origin {
  display: block;
  color: var(--portal-muted);
  font-size: 10px;
  line-height: 1.4;
  white-space: normal;
}
@media (max-width: 760px) {
  .file-origin { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .drive-restrictions { gap: 3px 5px; }
  .drive-time small { display: none; }
}
</style>

<style scoped>
.file-review-reason { margin:5px 0 0;font-size:12px;line-height:1.55;color:var(--portal-muted);overflow-wrap:anywhere;display:-webkit-box;-webkit-line-clamp:2;-webkit-box-orient:vertical;overflow:hidden; }
.file-review-reason strong { font-weight:600;color:var(--portal-text); }
</style>
