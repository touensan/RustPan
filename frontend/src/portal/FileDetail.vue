<template>
  <section class="detail-page" v-loading="loading">
    <router-link class="back-link" :to="{ path: '/', query: route.query }"
      ><WyIcon :d="iLeft" />返回公开文件列表</router-link
    >
    <el-card v-if="error && !file && !cleaned" shadow="never" class="unavailable-card"
      ><el-result :icon="errorStatus === 423 ? 'warning' : 'info'" :title="unavailableTitle" :sub-title="error"
        ><template #extra><el-button @click="load">重新加载</el-button><a class="primary-link" href="/admin/index">前往我的网盘</a></template></el-result
      ></el-card
    >
    <el-card v-else-if="cleaned" shadow="never" class="cleaned-card"
      ><el-result icon="info" title="文件已按公共空间规则清理" :sub-title="cleaned.message" />
      <h1>{{ cleaned.file.name }}</h1>
      <p>{{ sizeText(cleaned.file.byteSize) }} · 清理时间 {{ dateText(cleaned.file.cleanedAt) }} <small>UTC+8</small></p>
      <p>此链接保留清理说明，文件已无法下载或预览。你可以联系上传者重新分享文件。</p>
      <p v-if="site?.contact.contactEnabled">需要帮助时，可使用页面下方的“{{ site.contact.contactTitle || '联系站长' }}”入口。</p>
      <router-link class="primary-link" :to="{ path: '/', query: route.query }">浏览其他公开文件</router-link></el-card
    >
    <template v-else-if="file">
      <div class="detail-layout">
        <main class="detail-primary">
          <el-card shadow="never" class="preview-card preview-primary">
            <el-alert v-if="error" :title="error" type="warning" :closable="false" class="portal-notice" />
            <el-alert v-if="previewError" :title="previewError" type="warning" :closable="false" class="preview-error-note"><el-button link type="primary" @click="preview">重新加载</el-button></el-alert>
            <PanPurchase v-if="file.priceCents > 0 && !contentRestricted" kind="file" :ref-id="file.fileId" @access="paidAccess" />
            <section v-if="contentRestricted" class="restricted-preview" :class="[`restricted-${moderationStatus}`, { 'moderation-active': moderationActive }]" aria-live="polite">
              <el-icon v-if="moderationActive"><Loading /></el-icon><span v-else class="kind-tile"><WyIcon :d="iShield" /></span>
              <div>
                <strong>{{ restrictionTitle }}</strong>
                <p>{{ restrictionDescription }}</p>
                <p v-if="queueEstimateText" class="queue-estimate">
                  {{ queueEstimateText }}
                </p>
                <small>文件详情仍可查看；预览、下载和外部引用将在检测通过后开放。</small>
              </div>
            </section>
            <el-form v-else-if="needsCode" class="preview-access" label-position="top" @submit.prevent="unlock"
              ><el-form-item label="输入提取码后预览文件"
                ><div class="unlock-row"><el-input ref="codeInput" v-model="code" type="password" show-password maxlength="256" placeholder="请输入分享者提供的提取码" autocomplete="off" /><el-button type="primary" native-type="submit" :loading="unlocking">验证提取码</el-button></div></el-form-item
              ></el-form
            >
            <template v-else>
              <p v-if="previewLoading || mediaPending" class="preview-progress-note" role="status" aria-live="polite">
                <el-icon><Loading /></el-icon><span>{{ mediaPending ? (previewKind === 'image' ? '图片正在由浏览器逐步加载，可边加载边查看' : '预览已开始加载，媒体缓冲不会遮住内容') : '正在获取预览地址' }}</span>
              </p>
              <div class="preview-surface" :class="`preview-${previewKind || 'unknown'}`">
                <p v-if="textTruncated" class="secondary">仅预览前 256 KiB；完整内容请下载后查看。</p>
                <div v-if="previewKind === 'text' || mediaUrl" class="native-preview">
                  <MarkdownPreview v-if="previewKind === 'text' && !previewError && file.extension.toLowerCase() === 'md'" :text="textPreview" /><pre v-else-if="previewKind === 'text' && !previewError" class="text-preview">{{ textPreview || (previewLoading ? '正在读取文本…' : '（空文本）') }}</pre>
                  <iframe v-else-if="previewKind === 'pdf'" :src="mediaUrl" :title="`${file.name} 在线预览`" referrerpolicy="no-referrer" @load="mediaReady" />
                  <template v-else-if="previewKind === 'image'">
                    <button class="image-zoom" type="button" aria-label="放大查看图片" title="放大查看图片" aria-haspopup="dialog" :disabled="!!previewError" @click="openImage">
                      <img ref="imageElement" class="native-image" :src="mediaUrl" :alt="file.name" decoding="auto" fetchpriority="high" @load="mediaReady" @error="mediaFailed" />
                    </button>
                    <ElImageViewer v-if="imageScale" :url-list="[mediaUrl]" :scale="imageScale" teleported hide-on-click-modal @close="imageScale = 0" @error="imageScale = 0" />
                  </template>
                  <video v-else-if="previewKind === 'video'" ref="mediaElement" :src="mediaUrl" controls preload="metadata" playsinline @loadedmetadata="mediaReady" @error="mediaFailed" />
                  <audio v-else-if="previewKind === 'audio'" ref="mediaElement" :src="mediaUrl" controls preload="metadata" @loadedmetadata="mediaReady" @error="mediaFailed" />
                </div>
                <div v-else-if="previewKind === 'office'" class="preview-placeholder">
                  <span class="kind-tile"><WyIcon :d="iText" /></span><strong>Office 文档在线预览</strong><span>预览时会由 Microsoft 通过受控临时地址读取文件。</span><el-button type="primary" @click="preview">打开在线预览</el-button>
                </div>
                <div v-else-if="!previewKind" class="preview-placeholder">
                  <span class="kind-tile"><WyIcon :d="iFile" /></span><strong>此格式暂不支持在线预览</strong><span>请下载后使用对应应用打开。</span>
                </div>
              </div>
            </template>
          </el-card>
          <el-card shadow="never" class="links-card"
            ><template #header
              ><div class="section-heading">
                <h2>文件分享</h2>
                <span class="secondary">链接仍会实时校验访问权限</span>
              </div></template
            >
            <el-tabs v-model="shareTab" class="share-tabs">
              <el-tab-pane label="文件外链" name="links"
                ><p v-if="referenceRestricted" class="secondary link-explanation">{{ contentRestricted ? restrictionTitle : '当前文件不可引用' }}，当前不提供预览、下载或外部引用链接。</p>
                <p v-else-if="protectedLinks" class="secondary link-explanation">此文件需要{{ file.passwordRequired ? '提取码' : '购买授权' }}；完成验证后可在本页预览或下载，不生成可绕过授权的永久直链。</p>
                <p v-else-if="file.visibility === 'private' || file.visibility === 'paused'" class="secondary link-explanation">此文件当前不是公开资源，链接只对已授权账号有效。</p>
                <div v-if="!referenceRestricted" class="link-list">
                  <div v-for="item in externalLinks" :key="item.label" class="link-row">
                    <strong>{{ item.label }}</strong
                    ><el-input :model-value="item.value" readonly /><el-button class="copy-button" @click="copy(item.value, item.label, $event)">复制</el-button>
                  </div>
                </div></el-tab-pane
              >
              <el-tab-pane label="代码调用" name="code"
                ><p v-if="!embedCodes.length" class="secondary empty-tab">当前文件不提供外站嵌入代码。</p>
                <div v-else class="link-list embed-list">
                  <div v-for="item in embedCodes" :key="item.label" class="link-row embed-row">
                    <strong>{{ item.label }}</strong
                    ><el-input :model-value="item.value" type="textarea" :autosize="{ minRows: 2, maxRows: 5 }" resize="none" readonly /><el-button class="copy-button" @click="copy(item.value, item.label, $event)">复制</el-button>
                  </div>
                </div></el-tab-pane
              >
            </el-tabs>
          </el-card>
        </main>
        <aside class="detail-aside">
          <el-card shadow="never" class="file-head-card">
            <div class="file-head">
              <FileTile :name="file.name" :size="52" />
              <div>
                <h1>{{ file.name }}</h1>
                <p>{{ sizeText(file.size) }} · {{ file.extension.toUpperCase() || '文件' }} · {{ file.storageProfile?.speedClass === 'high_speed' ? '高速文件' : '普通文件' }}</p>
              </div>
            </div>
            <div v-if="!needsCode" class="detail-actions"><el-button class="download-button" type="primary" size="large" :loading="downloading" :disabled="contentRestricted || (file.priceCents > 0 && !paidAllowed)" @click="download"><WyIcon v-if="!downloading" :d="iDownload" /><span>下载文件</span></el-button><el-button @click="copyPage"><WyIcon :d="iLink" /><span>复制链接</span></el-button><el-button v-if="previewKind && previewKind !== 'office'" :loading="previewLoading" :disabled="contentRestricted || (file.priceCents > 0 && !paidAllowed)" @click="preview"><WyIcon v-if="!previewLoading" :d="iRefresh" /><span>重新加载预览</span></el-button></div>
            <dl class="aside-file-info">
              <div><dt>文件状态</dt><dd class="safe-state" :class="{ 'state-pending': contentRestricted, 'state-danger': moderationStatus === 'blocked' }"><span></span>{{ fileStatusText }}</dd></div>
              <div><dt>上传时间</dt><dd class="structured-time"><span>{{ dateText(file.createdAt) }}</span><small>UTC+8</small></dd></div>
              <div><dt>访问范围</dt><dd>{{ file.visibility === 'public' ? '公开展示' : file.visibility === 'hidden' ? '仅链接访问' : '受限访问' }}</dd></div>
              <div v-if="file.passwordRequired"><dt>提取码</dt><dd>{{ needsCode || contentRestricted ? '需要提取码' : '提取码已验证' }}</dd></div>
              <div><dt>下载次数</dt><dd>{{ file.traffic?.totalDownloads || 0 }}</dd></div>
            </dl>
          </el-card>
          <el-card v-if="file.securitySummary" shadow="never" class="security-card"
            ><template #header><h2>安全检测</h2></template><SecuritySummary :summary="file.securitySummary" :file-type="file.extension"
          /></el-card>
        </aside>
      </div>
    </template>
  </section>
</template>
<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { useRoute } from 'vue-router'
import PanPurchase from '@/components/PanPurchase/index.vue'
import FileTile from '@/components/FileTile.vue'
import SecuritySummary from '@/components/SecuritySummary.vue'
import type { SecurityQueue } from '@/api/pan'
import { ElImageViewer, ElMessage, type InputInstance } from 'element-plus'
import { onlineMediaKind } from '@/utils/pan-media'
import { Loading } from '@element-plus/icons-vue'
import WyIcon from '@/components/WyIcon.vue'
import { iDownload, iFile, iLeft, iLink, iRefresh, iShield, iText } from '@/icons/line'
import MarkdownPreview from '@/components/MarkdownPreview.vue'
import { checkContent, dateText, getPublicFile, getPublicStreamUrl, getPublicText, PortalError, safeUrl, sizeText, translatePublicText, unlockFile, type CleanedFile, type PortalSite, type PublicFile } from './api'
defineProps<{ site?: PortalSite }>()
const route = useRoute(),
  file = ref<PublicFile>(),
  cleaned = ref<CleanedFile>(),
  loading = ref(false),
  error = ref(''),
  errorStatus = ref(0)
const paidAllowed = ref(false),
  shareTab = ref('links')
const needsCode = ref(false),
  code = ref(''),
  codeInput = ref<InputInstance>(),
  unlocking = ref(false),
  downloading = ref(false),
  previewLoading = ref(false),
  mediaPending = ref(false),
  previewError = ref(''),
  mediaUrl = ref(''),
  textPreview = ref(''),
  textTruncated = ref(false)
const mediaElement = ref<HTMLMediaElement>()
const imageElement = ref<HTMLImageElement>()
const imageScale = ref(0)
const previewKind = computed(() => {
  const profile = file.value?.previewProfile
  if (file.value?.extension.toLowerCase() === 'svg' && (!profile?.kind || ['text', 'image', 'unsupported'].includes(profile.kind))) return 'image'
  if (profile?.kind && ['text', 'image', 'video', 'audio', 'pdf'].includes(profile.kind)) return profile.kind
  const ext = file.value?.extension.toLowerCase()
  if (!ext) return ''
  const media = onlineMediaKind(ext)
  if (media) return media
  if (ext === 'pdf') return 'pdf'
  if (['doc', 'docx', 'xls', 'xlsx', 'ppt', 'pptx'].includes(ext)) return 'office'
  if (['txt', 'md', 'csv', 'json', 'log', 'yaml', 'yml', 'xml'].includes(ext)) return 'text'
  return ''
})
const directPreview = computed(() => ['image', 'video', 'audio', 'pdf'].includes(previewKind.value))
const autoPreview = computed(() => ['image', 'video', 'audio', 'pdf', 'text'].includes(previewKind.value))
const moderationStatus = computed(() => file.value?.securityStatus || file.value?.securitySummary?.status || '')
const contentRestricted = computed(() => file.value?.contentAllowed === false || ['pending', 'processing', 'manual_review', 'blocked'].includes(moderationStatus.value))
const referenceRestricted = computed(() => contentRestricted.value || file.value?.referenceAllowed === false)
const queueEstimate = computed<SecurityQueue | undefined>(() => file.value?.securitySummary?.queue)
const moderationActive = computed(() => (file.value?.securitySummary?.asyncModeration || ['pending', 'processing'].includes(moderationStatus.value)) && queueEstimate.value?.status !== 'repair_wait')
const unavailableTitle = computed(() => (errorStatus.value === 423 ? '文件正在安全检测' : '未能读取文件详情'))
const restrictionTitle = computed(
  () => file.value?.securitySummary?.storageUnavailable ? '文件不可用' : file.value?.securitySummary?.displayStatus ||
    (
      ({
        pending: '等待安全检测',
        processing: 'AI 正在检测',
        manual_review: '检测发现可能风险',
        blocked: '安全检测未通过',
      }) as Record<string, string>
    )[moderationStatus.value] || '文件当前受限',
)
const restrictionDescription = computed(() =>
  file.value?.securitySummary?.storageUnavailable ? '原文件当前不可读取，无法提供预览或下载；这与内容审核结论分开记录。' : queueEstimate.value?.status === 'repair_wait' ? '检测暂未完成，已停止自动重试。文件已保留，等待处理后重新检测。' : queueEstimate.value
    ? moderationStatus.value === 'processing'
      ? 'AI 正在分析文件内容，完成前不会开放内容访问。'
      : '文件已经保存并进入安全检测队列。'
    : file.value?.securitySummary?.description ||
      (
        {
          pending: '文件已经保存并进入安全检测队列。',
          processing: 'AI 正在分析文件内容，完成前不会开放内容访问。',
          manual_review: 'AI 检测发现了需要进一步确认的风险线索。',
          blocked: '本站安全检测未通过，文件已停止提供。',
        } as Record<string, string>
      )[moderationStatus.value] ||
      '当前状态不允许访问文件内容。',
)
function finiteNonNegative(value: unknown): number | undefined {
  if (value === null || value === undefined || value === '') return undefined
  const parsed = Number(value)
  return Number.isFinite(parsed) && parsed >= 0 ? parsed : undefined
}
function waitText(seconds: unknown): string {
  const value = finiteNonNegative(seconds)
  if (value === undefined) return ''
  if (value < 5) return '即将'
  if (value < 60) return `约 ${Math.ceil(value)} 秒后`
  if (value < 3600) return `约 ${Math.ceil(value / 60)} 分钟后`
  return `约 ${Math.ceil(value / 3600)} 小时后`
}
const queueEstimateText = computed(() => {
  const queue = queueEstimate.value
  if (queue?.message) return queue.message
  if (moderationStatus.value === 'processing' || queue?.status === 'processing') {
    if (queue?.message) return queue.message
    const eta = waitText(queue?.estimatedCompletionSeconds ?? file.value?.securitySummary?.etaSeconds ?? file.value?.etaSeconds)
    return eta ? `${eta}完成检测` : '当前文件正在检测'
  }
  const ahead = finiteNonNegative(queue?.ahead ?? file.value?.securitySummary?.queueAhead ?? file.value?.queueAhead) ?? (finiteNonNegative(queue?.position) === undefined ? undefined : Math.max(0, Number(queue?.position) - 1))
  const eta = waitText(queue?.estimatedStartSeconds ?? file.value?.securitySummary?.etaSeconds ?? file.value?.etaSeconds)
  if (ahead === undefined) return queue?.message || (eta ? `${eta}开始检测` : moderationStatus.value === 'pending' ? '已进入队列，正在计算前方文件数量和预计时间' : '')
  return `${ahead ? `前方还有 ${ahead} 个文件` : '前方没有其他文件'}${eta ? `，${eta}开始检测` : '，即将开始检测'}`
})
const fileStatusText = computed(
  () => file.value?.securitySummary?.displayStatus ||
    (
      ({
        normal: '已通过',
        approved: '已通过',
        pending: '待检测',
        processing: '检测中',
        manual_review: '可能有风险',
        blocked: '未通过',
      }) as Record<string, string>
    )[moderationStatus.value] || '待确认',
)
const protectedLinks = computed(() => !!file.value && (file.value.passwordRequired || file.value.priceCents > 0))
const shareable = computed(() => !!file.value && !referenceRestricted.value && !protectedLinks.value && ['public', 'hidden'].includes(file.value.visibility))
const onlineMedia = computed(() => ['image', 'audio', 'video'].includes(previewKind.value))
function absoluteUrl(value?: string | null): string {
  const safe = safeUrl(value)
  if (!safe) return ''
  try {
    return new URL(safe, location.origin).href
  } catch {
    return ''
  }
}
const externalLinks = computed(() => {
  if (!file.value || !shareable.value) return []
  const rows: { label: string; value: string }[] = []
  const previewUrl = onlineMedia.value && absoluteUrl(file.value.previewUrl)
  const downloadUrl = absoluteUrl(file.value.downloadUrl)
  if (previewUrl) rows.push({ label: '在线链接', value: previewUrl })
  if (downloadUrl) rows.push({ label: '下载链接', value: downloadUrl })
  return rows
})
const embedCodes = computed(() => {
  if (!file.value || !shareable.value || !onlineMedia.value) return []
  const previewUrl = absoluteUrl(file.value.previewUrl)
  if (!previewUrl) return []
  const name = file.value.name.replaceAll('&', '&amp;').replaceAll('"', '&quot;').replaceAll('<', '&lt;').replaceAll('>', '&gt;')
  const tag = previewKind.value === 'image' ? `<img src="${previewUrl}" alt="${name}" style="max-width:100%;height:auto">` : `<${previewKind.value} src="${previewUrl}" controls preload="metadata"${previewKind.value === 'video' ? ' playsinline' : ''}></${previewKind.value}>`
  const iframe = `<iframe src="${previewUrl}" title="${name}" loading="lazy" style="width:100%;min-height:360px;border:0" allowfullscreen></iframe>`
  return [
    { label: 'HTML 嵌入', value: tag },
    { label: 'iframe 嵌入', value: iframe },
    { label: 'UBB 代码', value: `[${previewKind.value}]${previewUrl}[/${previewKind.value}]` },
  ]
})
let statusPollCount = 0
let version = 0,
  pageController = new AbortController(),
  statusTimer: number | undefined
const message = (failure: unknown) => (failure instanceof Error ? failure.message : '操作失败，请稍后重试')
const aborted = (failure: unknown) => failure instanceof DOMException && failure.name === 'AbortError'
function handleError(failure: unknown) {
  error.value = message(failure)
  errorStatus.value = failure instanceof PortalError ? failure.status : 0
  if (errorStatus.value === 401) {
    needsCode.value = true
    closePreview()
    codeInput.value?.focus()
  }
}
function fragmentCode() {
  const params = new URLSearchParams(location.hash.slice(1))
  const value = params.get('code') || ''
  if (location.hash) history.replaceState(history.state, '', location.pathname + location.search)
  return [...value].length <= 256 && !/[\u0000-\u001f\u007f]/.test(value) ? value : ''
}
async function load() {
  document.querySelector('meta[name="robots"]')?.setAttribute('content', 'noindex, nofollow')
  if (statusTimer !== undefined) {
    window.clearTimeout(statusTimer)
    statusTimer = undefined
  }
  pageController.abort()
  pageController = new AbortController()
  const current = ++version,
    id = String(route.params.id || '')
  code.value = fragmentCode()
  file.value = undefined
  cleaned.value = undefined
  error.value = ''
  errorStatus.value = 0
  needsCode.value = false
  paidAllowed.value = false
  unlocking.value = false
  downloading.value = false
  previewLoading.value = false
  closePreview()
  if (!/^[a-f0-9]{32,64}$/.test(id)) {
    error.value = '文件链接无效或已经失效'
    errorStatus.value = 404
    document.title = '文件暂不可用'
    return
  }
  statusPollCount = 0
  loading.value = true
  try {
    const data = await getPublicFile(id, pageController.signal)
    if (current !== version) return
    if ('cleaned' in data) {
      cleaned.value = data
      document.title = '文件已清理'
      return
    }
    const source = [data.name, data.securitySummary?.description || '']
    const translated = await translatePublicText(source, 'file_detail')
    if (current !== version) return
    data.name = translated[0] || data.name
    if (data.securitySummary && translated[1]) data.securitySummary.description = translated[1]
    file.value = data
    document.title = data.name
    if (contentRestricted.value) {
      scheduleModeration(current, data.fileId)
      return
    }
    if (data.passwordRequired) {
      try {
        await checkContent(data.fileId, false, pageController.signal)
      } catch (failure) {
        if (current !== version || aborted(failure)) return
        if (failure instanceof PortalError && failure.status === 401) needsCode.value = true
        else handleError(failure)
      }
    }
    if (current !== version) return
    if (needsCode.value && code.value) await unlock()
    else if (!needsCode.value && autoPreview.value && (!data.priceCents || paidAllowed.value)) await preview()
  } catch (failure) {
    if (current === version && !aborted(failure)) {
      handleError(failure)
      document.title = '文件暂不可用'
    }
  } finally {
    if (current === version) loading.value = false
  }
}
function scheduleModeration(current: number, id: string) {
  if (statusTimer !== undefined) window.clearTimeout(statusTimer)
  if (!moderationActive.value || statusPollCount >= 75) {
    statusTimer = undefined
    return
  }
  statusPollCount += 1
  statusTimer = window.setTimeout(async () => {
    statusTimer = undefined
    if (current !== version) return
    try {
      const data = await getPublicFile(id, pageController.signal)
      if (current !== version || 'cleaned' in data) return
      const source = [data.name, data.securitySummary?.description || '']
      const translated = await translatePublicText(source, 'file_detail')
      if (current !== version) return
      data.name = translated[0] || data.name
      if (data.securitySummary && translated[1]) data.securitySummary.description = translated[1]
      const wasRestricted = contentRestricted.value
      file.value = data
      if (contentRestricted.value && !wasRestricted) closePreview()
      if (wasRestricted && !contentRestricted.value) {
        void load()
        return
      }
      scheduleModeration(current, id)
    } catch (failure) {
      if (current === version && !aborted(failure)) scheduleModeration(current, id)
    }
  }, 8000)
}
async function unlock() {
  if (!file.value || unlocking.value) return
  if (!code.value.trim()) {
    error.value = '请输入文件提取码'
    codeInput.value?.focus()
    return
  }
  unlocking.value = true
  error.value = ''
  try {
    await unlockFile(file.value.fileId, code.value, pageController.signal)
    code.value = ''
    needsCode.value = false
    ElMessage.success('提取码验证成功')
    if (autoPreview.value && (!file.value.priceCents || paidAllowed.value)) await preview()
  } catch (failure) {
    if (!aborted(failure)) handleError(failure)
  } finally {
    unlocking.value = false
  }
}
async function download() {
  if (!file.value || downloading.value || contentRestricted.value) return
  downloading.value = true
  error.value = ''
  try {
    await checkContent(file.value.fileId, false, pageController.signal)
    const granted = file.value.accessScope === 'privileged' ? await getPublicStreamUrl(file.value.fileId, 'download', pageController.signal) : undefined
    const href = granted ? safeUrl(granted.url) : safeUrl(file.value.downloadUrl)
    if (!href) throw new PortalError('下载地址无效，请重新加载')
    const link = document.createElement('a')
    link.href = href
    link.download = file.value.name
    link.referrerPolicy = 'no-referrer'
    document.body.appendChild(link)
    link.click()
    link.remove()
    ElMessage.success('下载已开始')
  } catch (failure) {
    if (!aborted(failure)) handleError(failure)
  } finally {
    downloading.value = false
  }
}
async function preview() {
  if (!file.value || !previewKind.value || previewLoading.value || contentRestricted.value) return
  previewLoading.value = true
  previewError.value = ''
  error.value = ''
  try {
    if (directPreview.value && file.value.accessScope !== 'privileged') {
      const directUrl = safeUrl(file.value.previewUrl)
      if (!directUrl) throw new PortalError('预览地址无效，请重新加载')
      mediaPending.value = true
      mediaUrl.value = directUrl
      return
    }
    await checkContent(file.value.fileId, true, pageController.signal)
    if (previewKind.value === 'office') {
      const link = document.createElement('a')
      link.href = `/o/${file.value.fileId}`
      link.target = '_blank'
      link.rel = 'noopener noreferrer'
      document.body.appendChild(link)
      link.click()
      link.remove()
    } else {
      if (previewKind.value === 'text') {
        const content = await getPublicText(file.value.fileId, file.value.size, pageController.signal, file.value.previewProfile)
        textPreview.value = content.text
        textTruncated.value = content.truncated
      } else {
        const granted = file.value.accessScope === 'privileged' ? await getPublicStreamUrl(file.value.fileId, 'preview', pageController.signal) : undefined
        const nextUrl = granted ? safeUrl(granted.url) : safeUrl(file.value.previewUrl)
        if (!nextUrl) throw new PortalError('预览地址无效，请重新加载')
        mediaPending.value = true
        mediaUrl.value = nextUrl
      }
    }
  } catch (failure) {
    if (!aborted(failure)) {
      previewError.value = message(failure)
      if (failure instanceof PortalError && failure.status === 401) handleError(failure)
    }
  } finally {
    previewLoading.value = false
  }
}
function paidAccess(allowed: boolean) {
  paidAllowed.value = allowed
  if (allowed && errorStatus.value === 402) {
    error.value = ''
    errorStatus.value = 0
  }
  if (allowed && autoPreview.value && !contentRestricted.value) preview()
  else if (!allowed) closePreview()
}
function openImage() {
  const image = imageElement.value
  if (!image || !mediaUrl.value || contentRestricted.value || needsCode.value || previewError.value) return
  // The viewer fits large originals to the viewport. Enlarge small originals too.
  imageScale.value = Math.max(1, Math.min(2, window.innerWidth / image.naturalWidth, window.innerHeight / image.naturalHeight))
}
function closePreview() {
  imageScale.value = 0
  mediaElement.value?.pause()
  mediaElement.value?.removeAttribute('src')
  mediaElement.value?.load()
  textPreview.value = ''
  textTruncated.value = false
  mediaUrl.value = ''
  mediaPending.value = false
  previewError.value = ''
}
function copyPage(event: MouseEvent) {
  if (file.value) void copy(`${location.origin}/f/${file.value.fileId}`, '文件链接', event)
}
async function copy(value: string, label: string, event?: MouseEvent) {
  const button = event?.currentTarget as HTMLElement | null
  try {
    await navigator.clipboard.writeText(value)
    ElMessage.success(`${label}已复制`)
  } catch {
    ElMessage.warning('复制失败，请手动选择文本')
  } finally {
    button?.blur()
  }
}
function mediaReady() {
  mediaPending.value = false
}
async function mediaFailed() {
  imageScale.value = 0
  mediaPending.value = false
  previewError.value = '预览内容加载失败，可以重试或下载后打开。'
  if (file.value) {
    try {
      await checkContent(file.value.fileId, true, pageController.signal)
    } catch (failure) {
      if (!aborted(failure)) {
        previewError.value = message(failure)
        if (failure instanceof PortalError && failure.status === 401) handleError(failure)
      }
    }
  }
}
watch(() => [route.params.id, route.hash], load, { immediate: true })
onBeforeUnmount(() => {
  version++
  if (statusTimer !== undefined) window.clearTimeout(statusTimer)
  pageController.abort()
  code.value = ''
  closePreview()
})
</script>
<style scoped>
.detail-layout { display: grid; grid-template-columns: minmax(0, 1fr) 340px; gap: 16px; align-items: start; }
.detail-primary, .detail-aside { display: grid; gap: 14px; min-width: 0; }
.detail-aside { position: sticky; top: 16px; }
#app .preview-card :deep(.el-card__body) { padding: 12px !important; }
.file-head { display: flex; align-items: flex-start; gap: 14px; min-width: 0; }
.file-head > div { min-width: 0; }
.file-head h1 { font-size: 16px; font-weight: 600; line-height: 1.5; }
.file-head p { margin: 2px 0 0; color: var(--wy-muted); font-size: 13px; line-height: 1.6; }
.file-head-card .detail-actions { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 8px; margin: 16px 0 6px; }
.file-head-card .detail-actions .el-button { width: 100%; padding-right: 8px; padding-left: 8px; }
.file-head-card .download-button { grid-column: 1 / -1; height: 42px; font-size: 15px; font-weight: 600; }
.file-head-card .detail-actions > .el-button:nth-child(2):last-child { grid-column: 1 / -1; }
.preview-progress-note { display: flex; align-items: center; gap: 8px; margin: 0 0 12px; padding: 10px 14px; border-radius: 12px; background: var(--wy-soft); color: var(--wy-regular); font-size: 13px; line-height: 1.5; }
.preview-progress-note > .el-icon { flex: 0 0 auto; color: var(--el-color-primary); animation: preview-spin 1.1s linear infinite; }
@keyframes preview-spin { to { transform: rotate(360deg); } }
.preview-error-note { margin-bottom: 12px; }
.preview-surface { display: flex; flex-direction: column; align-items: center; justify-content: center; min-height: 420px; overflow: hidden; border-radius: 12px; background: var(--wy-soft); }
.preview-surface .native-preview { display: flex; align-items: center; justify-content: center; width: 100%; min-height: 420px; padding: 14px; }
.preview-surface > .secondary { margin: 14px 14px 0; }
.image-zoom { min-width: 0; max-width: 100%; padding: 0; border: 0; background: transparent; cursor: zoom-in; }
.image-zoom:disabled { cursor: default; }
.image-zoom:focus-visible { outline: 2px solid var(--el-color-primary); outline-offset: 3px; }
.preview-surface .native-image { display: block; width: auto; max-width: 100%; height: auto; max-height: min(620px, 68vh); border-radius: 10px; object-fit: contain; }
.preview-surface video { max-width: 100%; max-height: min(620px, 68vh); border-radius: 10px; }
.preview-surface audio { margin: auto; }
.preview-surface iframe { display: block; width: 100%; height: min(560px, 65vh); min-height: 390px; border: 0; border-radius: 10px; background: #fff; }
.preview-text, .preview-text .native-preview, .preview-pdf .native-preview { align-items: stretch; }
.text-preview { width: 100%; max-height: min(440px, 52vh); overflow: auto; overscroll-behavior: contain; }
.preview-placeholder { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 8px; min-height: 280px; padding: 24px; color: var(--wy-muted); text-align: center; }
.preview-placeholder > .kind-tile { --tile: 60px; margin-bottom: 8px; background: var(--wy-surface); }
.preview-placeholder strong { color: var(--wy-text); font-size: 16px; font-weight: 600; }
.preview-placeholder span { max-width: 380px; font-size: 14px; line-height: 1.7; }
.preview-placeholder .el-button { margin-top: 8px; }
.restricted-preview { display: flex; align-items: flex-start; gap: 16px; min-height: 190px; padding: 26px; border-radius: 12px; background: var(--wy-soft); }
.restricted-preview > .el-icon { flex: 0 0 auto; width: 44px; height: 44px; color: var(--wy-muted); font-size: 26px; }
.restricted-preview > .kind-tile { --tile: 44px; background: var(--wy-surface); }
.restricted-preview.moderation-active > .el-icon { animation: preview-spin 1.1s linear infinite; }
.restricted-preview strong { display: block; color: var(--wy-text); font-size: 16px; font-weight: 600; line-height: 1.5; }
.restricted-preview p { margin: 8px 0 0; color: var(--wy-regular); line-height: 1.7; }
.restricted-preview small { display: block; margin-top: 14px; color: var(--wy-muted); font-size: 13px; line-height: 1.6; }
.restricted-preview .queue-estimate { display: inline-block; padding: 7px 12px; border-radius: 10px; background: var(--wy-surface); color: var(--wy-text); font-weight: 600; }
.restricted-blocked > .kind-tile { color: var(--wy-danger-ink); }
.preview-access { max-width: 520px; margin: 56px auto; }

.share-tabs :deep(.el-tabs__header) { margin-bottom: 16px; }
.copy-button { min-width: 76px; margin: 0; }
.embed-row { align-items: start; }
.embed-row strong { padding-top: 9px; }
.embed-row :deep(.el-textarea__inner) { min-height: 58px !important; padding: 10px 14px; line-height: 1.6; overflow-wrap: anywhere; white-space: pre-wrap; }
.empty-tab { margin: 4px 0; }
.aside-file-info { margin: 0; }
.aside-file-info > div { display: flex; justify-content: space-between; gap: 16px; padding: 10px 0; border-bottom: 1px solid var(--wy-line); font-size: 13.5px; line-height: 20px; }
.aside-file-info > div:last-child { padding-bottom: 0; border-bottom: 0; }
.aside-file-info dt { flex: 0 0 auto; color: var(--wy-muted); }
.aside-file-info dd { margin: 0; font-weight: 500; text-align: right; overflow-wrap: anywhere; }
.aside-file-info .safe-state { display: flex; align-items: center; gap: 7px; color: var(--wy-success-ink); }
.aside-file-info .safe-state.state-pending { color: var(--wy-info-ink); }
.aside-file-info .safe-state.state-danger { color: var(--wy-danger-ink); }
.safe-state span { width: 7px; height: 7px; border-radius: 50%; background: currentColor; }
.structured-time { display: flex; flex-wrap: wrap; align-items: baseline; justify-content: flex-end; gap: 0 6px; }
.structured-time small { color: var(--wy-muted); font-size: 11px; font-weight: 400; }
@media (max-width: 960px) {
  .detail-layout { display: flex; flex-direction: column; align-items: stretch; gap: 12px; }
  .detail-primary, .detail-aside { display: contents; }
  .file-head-card { order: -1; }
}
@media (max-width: 680px) {
  #app .preview-card :deep(.el-card__body) { padding: 8px !important; }
  .preview-surface, .preview-surface .native-preview { min-height: 220px; }
  .preview-surface .native-preview { padding: 6px; }
  .preview-surface .native-image, .preview-surface video { max-height: 420px; }
  .preview-surface iframe { height: 420px; min-height: 420px; }
  .restricted-preview { min-height: 160px; gap: 12px; padding: 18px 16px; }
  .preview-access { margin: 28px 10px; }
  .embed-row strong { padding-top: 0; }
}
</style>
