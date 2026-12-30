<template>
  <section class="detail-page" v-loading="loading">
    <router-link class="back-link" :to="{ path: '/', query: route.query }"
      ><el-icon><ArrowLeft /></el-icon>返回公开文件列表</router-link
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
            <template #header
              ><div class="preview-heading">
                <el-icon class="detail-icon"><Document /></el-icon>
                <div>
                  <h1>{{ file.name }}</h1>
                  <p>
                    {{ sizeText(file.size) }} ·
                    {{ file.extension.toUpperCase() || '文件' }} · {{ file.storageProfile?.speedClass === 'high_speed' ? '高速文件' : '普通文件' }}
                  </p>
                </div>
              </div></template
            >
            <el-alert v-if="error" :title="error" type="warning" :closable="false" class="portal-notice" />
            <el-alert v-if="previewError" :title="previewError" type="warning" :closable="false" class="preview-error-note"><el-button link type="primary" @click="preview">重新加载</el-button></el-alert>
            <PanPurchase v-if="file.priceCents > 0 && !contentRestricted" kind="file" :ref-id="file.fileId" @access="paidAccess" />
            <section v-if="contentRestricted" class="restricted-preview" :class="[`restricted-${moderationStatus}`, { 'moderation-active': moderationActive }]" aria-live="polite">
              <el-icon><Loading v-if="moderationActive" /><Document v-else /></el-icon>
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
                  <el-icon><Document /></el-icon><strong>Office 文档在线预览</strong><span>预览时会由 Microsoft 通过受控临时地址读取文件。</span><el-button type="primary" :icon="View" @click="preview">打开在线预览</el-button>
                </div>
                <div v-else-if="!previewKind" class="preview-placeholder">
                  <el-icon><Document /></el-icon><strong>此格式暂不支持在线预览</strong><span>请下载后使用对应应用打开。</span>
                </div>
              </div>
            </template>
            <div v-if="!needsCode" class="detail-actions"><el-button type="primary" :icon="Download" :loading="downloading" :disabled="contentRestricted || (file.priceCents > 0 && !paidAllowed)" @click="download">下载文件</el-button><el-button v-if="previewKind && previewKind !== 'office'" :icon="View" :loading="previewLoading" :disabled="contentRestricted || (file.priceCents > 0 && !paidAllowed)" @click="preview">重新加载预览</el-button><el-tag v-if="file.passwordRequired && !contentRestricted" type="success" effect="plain">提取码已验证</el-tag></div>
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
              <el-tab-pane label="文件详情" name="details"
                ><dl class="tab-file-info">
                  <div>
                    <dt>文件类型</dt>
                    <dd>{{ file.extension.toUpperCase() || '文件' }}</dd>
                  </div>
                  <div>
                    <dt>文件大小</dt>
                    <dd>{{ sizeText(file.size) }}</dd>
                  </div>
                  <div>
                    <dt>上传时间</dt>
                    <dd class="structured-time">
                      <span>{{ dateText(file.createdAt) }}</span
                      ><small>UTC+8</small>
                    </dd>
                  </div>
                  <div>
                    <dt>访问范围</dt>
                    <dd>
                      {{ file.visibility === 'public' ? '公开展示' : file.visibility === 'hidden' ? '仅链接访问' : '受限访问' }}
                    </dd>
                  </div>
                </dl></el-tab-pane
              >
            </el-tabs>
          </el-card>
        </main>
        <aside class="detail-aside">
          <el-card v-if="file.securitySummary" shadow="never" class="security-card"
            ><template #header><h2>安全检测</h2></template><SecuritySummary :summary="file.securitySummary" :file-type="file.extension"
          /></el-card>
          <el-card shadow="never" class="file-info-card"
            ><template #header><h2>文件信息</h2></template>
            <dl class="aside-file-info">
              <div>
                <dt>文件类型</dt>
                <dd>{{ file.extension.toUpperCase() || '文件' }}</dd>
              </div>
              <div>
                <dt>文件大小</dt>
                <dd>{{ sizeText(file.size) }}</dd>
              </div>
              <div>
                <dt>上传时间</dt>
                <dd class="structured-time">
                  <span>{{ dateText(file.createdAt) }}</span
                  ><small>UTC+8</small>
                </dd>
              </div>
              <div>
                <dt>下载次数</dt>
                <dd>{{ file.traffic?.totalDownloads || 0 }}</dd>
              </div>
              <div>
                <dt>文件状态</dt>
                <dd
                  class="safe-state"
                  :class="{
                    'state-pending': contentRestricted,
                    'state-danger': moderationStatus === 'blocked',
                  }"
                >
                  <span></span>{{ fileStatusText }}
                </dd>
              </div>
              <div class="filename-row">
                <dt>文件名称</dt>
                <dd>{{ file.name }}</dd>
              </div>
            </dl></el-card
          >
        </aside>
      </div>
    </template>
  </section>
</template>
<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { useRoute } from 'vue-router'
import PanPurchase from '@/components/PanPurchase/index.vue'
import SecuritySummary from '@/components/SecuritySummary.vue'
import type { SecurityQueue } from '@/api/pan'
import { ElImageViewer, ElMessage, type InputInstance } from 'element-plus'
import { streamKind } from '@/utils/pan-media'
import { ArrowLeft, Document, Download, Loading, View } from '@element-plus/icons-vue'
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
  if (['jpg', 'jpeg', 'png', 'gif', 'webp', 'bmp', 'avif', 'svg'].includes(ext)) return 'image'
  const stream = streamKind(ext)
  if (stream) return stream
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
const streaming = computed(() => previewKind.value === 'audio' || previewKind.value === 'video')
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
  const previewUrl = streaming.value && absoluteUrl(file.value.previewUrl)
  const downloadUrl = absoluteUrl(file.value.downloadUrl)
  if (previewUrl) rows.push({ label: '在线链接', value: previewUrl })
  if (downloadUrl) rows.push({ label: '下载链接', value: downloadUrl })
  return rows
})
const embedCodes = computed(() => {
  if (!file.value || !shareable.value || (!streaming.value && previewKind.value !== 'image')) return []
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
.detail-layout {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(300px, 25%);
  gap: 16px;
  align-items: start;
}
.detail-primary,
.detail-aside {
  display: grid;
  gap: 14px;
}
.detail-aside {
  position: sticky;
  top: 76px;
}
.preview-card,
.security-card,
.traffic-card {
  margin: 0;
}
.preview-primary {
  overflow: hidden;
}
.preview-heading {
  display: flex;
  align-items: center;
  gap: 11px;
  min-width: 0;
}
.preview-heading > div {
  min-width: 0;
}
.preview-heading h1 {
  font-size: 17px;
  margin: 0 0 3px;
  overflow-wrap: anywhere;
}
.preview-heading p {
  font-size: 12px;
  color: var(--portal-muted);
  margin: 0;
}
.preview-progress-note {
  display: flex;
  align-items: center;
  gap: 7px;
  margin: 0 0 9px;
  padding: 7px 10px;
  border-radius: 7px;
  background: var(--el-color-primary-light-9);
  color: var(--portal-muted);
  font-size: 12px;
  line-height: 1.5;
}
.preview-progress-note > .el-icon {
  flex: 0 0 auto;
  color: var(--el-color-primary);
  animation: preview-spin 1.1s linear infinite;
}
@keyframes preview-spin {
  to {
    transform: rotate(360deg);
  }
}
.preview-error-note {
  margin-bottom: 9px;
}
.preview-surface {
  min-height: 300px;
  background: var(--el-fill-color-light);
  border: 1px solid var(--portal-border);
  border-radius: 8px;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  overflow: hidden;
}
.preview-surface .native-preview {
  display: flex;
  width: 100%;
  min-height: 300px;
  align-items: flex-start;
  justify-content: center;
  padding: 10px;
  background: transparent;
}
.image-zoom {
  max-width: 100%;
  min-width: 0;
  padding: 0;
  border: 0;
  background: transparent;
  cursor: zoom-in;
}
.image-zoom:disabled {
  cursor: default;
}
.image-zoom:focus-visible {
  outline: 2px solid var(--el-color-primary);
  outline-offset: 3px;
}
.preview-surface .native-image {
  display: block;
  width: auto;
  max-width: 100%;
  height: auto;
  max-height: min(620px, 68vh);
  object-fit: contain;
}
.preview-surface video {
  max-width: 100%;
  max-height: min(620px, 68vh);
}
.preview-surface audio {
  margin: auto;
}
.preview-text {
  align-items: stretch;
}
.preview-text .native-preview {
  align-items: stretch;
}
.text-preview {
  width: 100%;
  max-height: min(440px, 52vh);
  overflow: auto;
  overscroll-behavior: contain;
}
.preview-placeholder {
  display: flex;
  min-height: 260px;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 8px;
  text-align: center;
  color: var(--portal-muted);
  padding: 22px;
}
.preview-placeholder > .el-icon {
  font-size: 42px;
  color: #79a8e8;
}
.preview-placeholder strong {
  font-size: 15px;
  color: var(--portal-text);
}
.preview-placeholder span {
  font-size: 12px;
  max-width: 360px;
  line-height: 1.6;
}
.restricted-preview {
  display: flex;
  align-items: flex-start;
  gap: 14px;
  min-height: 190px;
  padding: 28px;
  border: 1px solid var(--el-color-info-light-7);
  border-radius: 9px;
  background: var(--el-color-info-light-9);
}
.restricted-preview > .el-icon {
  font-size: 30px;
  color: var(--el-color-info);
  flex: 0 0 auto;
}
.restricted-preview.moderation-active > .el-icon {
  animation: preview-spin 1.1s linear infinite;
}
.restricted-preview strong {
  display: block;
  font-size: 18px;
  color: var(--portal-text);
}
.restricted-preview p {
  margin: 8px 0 0;
  color: var(--portal-muted);
  line-height: 1.65;
}
.restricted-preview small {
  display: block;
  margin-top: 13px;
  color: var(--portal-muted);
  line-height: 1.6;
}
.restricted-preview .queue-estimate {
  display: inline-block;
  padding: 7px 10px;
  border-radius: 6px;
  background: color-mix(in srgb, var(--el-color-info-light-8) 72%, transparent);
  color: var(--portal-text);
  font-weight: 650;
}
.restricted-blocked {
  border-color: var(--el-color-danger-light-7);
  background: var(--el-color-danger-light-9);
}
.restricted-blocked > .el-icon {
  color: var(--el-color-danger);
}
.preview-access {
  max-width: 520px;
  margin: 60px auto;
}
.detail-actions {
  padding-top: 12px;
  display: flex;
  gap: 8px;
  align-items: center;
  flex-wrap: wrap;
}
.detail-aside h2 {
  font-size: 16px;
  margin: 0;
}
.detail-aside :deep(.security-heading > strong) {
  display: none;
}
.aside-metrics {
  display: grid;
  grid-template-columns: repeat(3, 1fr);
  gap: 7px;
}
.aside-metrics div {
  background: var(--el-fill-color-light);
  border-radius: 8px;
  padding: 10px 6px;
  text-align: center;
}
.aside-metrics strong,
.aside-metrics span {
  display: block;
}
.aside-metrics strong {
  font-size: 18px;
}
.aside-metrics span {
  font-size: 10px;
  color: var(--portal-muted);
  margin-top: 3px;
}
.traffic-note {
  font-size: 11px;
  margin: 10px 0 0;
}
.links-card {
  margin: 0;
}
.share-tabs :deep(.el-tabs__header) {
  margin-bottom: 14px;
}
.share-tabs :deep(.el-tabs__item) {
  font-weight: 650;
}
.tab-file-info {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 0 24px;
  margin: 0;
}
.tab-file-info div {
  display: flex;
  justify-content: space-between;
  gap: 12px;
  padding: 11px 0;
  border-bottom: 1px solid var(--portal-border);
}
.tab-file-info dt {
  font-size: 12px;
  color: var(--portal-muted);
}
.tab-file-info dd {
  font-size: 12px;
  font-weight: 650;
  margin: 0;
  text-align: right;
}
.empty-tab {
  margin: 4px 0;
}
.detail-layout {
  grid-template-columns: minmax(0, 1fr) minmax(320px, 28%);
}
.preview-card,
.security-card,
.file-info-card {
  margin: 0;
}
.preview-surface iframe {
  display: block;
  width: 100%;
  height: min(560px, 65vh);
  min-height: 390px;
  border: 0;
  border-radius: 5px;
  background: #fff;
}
.preview-pdf .native-preview {
  align-items: stretch;
}
.detail-aside h2 {
  font-size: 18px;
}
.aside-file-info {
  margin: 0;
}
.aside-file-info > div {
  display: flex;
  justify-content: space-between;
  gap: 16px;
  padding: 13px 2px;
  border-bottom: 1px solid var(--portal-border);
}
.aside-file-info dt {
  color: var(--portal-muted);
}
.aside-file-info dd {
  margin: 0;
  font-weight: 700;
  text-align: right;
  overflow-wrap: anywhere;
}
.aside-file-info .safe-state {
  display: flex;
  align-items: center;
  gap: 7px;
  color: var(--el-color-success);
}
.aside-file-info .safe-state.state-pending {
  color: var(--el-color-info);
}
.aside-file-info .safe-state.state-danger {
  color: var(--el-color-danger);
}
.safe-state span {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: currentColor;
}
.aside-file-info .filename-row {
  display: block;
  border-bottom: 0;
}
.filename-row dd {
  text-align: left;
  margin-top: 8px;
  line-height: 1.55;
}
.copy-button {
  min-width: 72px;
  height: 34px;
  margin: 0;
  border-radius: 8px;
}
.embed-row {
  align-items: start;
}
.embed-row strong {
  padding-top: 9px;
}
.embed-row :deep(.el-textarea__inner) {
  min-height: 58px !important;
  padding: 9px 12px;
  line-height: 1.55;
  overflow-wrap: anywhere;
  white-space: pre-wrap;
}
.embed-row .copy-button {
  margin-top: 1px;
}
.structured-time {
  display: flex;
  flex-direction: column;
  align-items: flex-end;
  gap: 2px;
}
.structured-time small {
  color: var(--portal-muted);
  font-size: 10px;
  line-height: 1;
  letter-spacing: 0.04em;
}
@media (max-width: 900px) {
  .detail-layout {
    grid-template-columns: 1fr;
  }
  .detail-aside {
    position: static;
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}
@media (max-width: 640px) {
  .detail-layout {
    gap: 14px;
  }
  .detail-aside {
    grid-template-columns: 1fr;
  }
  .preview-surface {
    min-height: 220px;
  }
  .preview-surface .native-preview {
    min-height: 220px;
    padding: 6px;
  }
  .preview-surface .native-image,
  .preview-surface video {
    max-height: 420px;
  }
  .preview-surface iframe {
    height: 420px;
    min-height: 420px;
  }
  .restricted-preview {
    min-height: 160px;
    padding: 20px;
  }
  .preview-access {
    margin: 60px auto;
  }
  .preview-heading h1 {
    font-size: 16px;
  }
  .embed-row strong {
    padding-top: 0;
  }
  .embed-row .copy-button {
    margin-top: 0;
  }
}
</style>
