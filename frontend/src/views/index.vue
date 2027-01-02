<template>
  <div class="app-container workspace">
    <template v-if="!canList">
      <header class="page-heading"><h1>欢迎回来，{{ user.nickName || user.name }}</h1></header>
      <el-card shadow="never">
        <el-empty description="当前账号尚未开通网盘权限，可联系管理员开通文件功能" :image-size="90"><el-button type="primary" @click="router.push('/account')">前往个人中心</el-button></el-empty>
      </el-card>
    </template>

    <template v-else>
      <header class="page-heading">
        <h1>欢迎回来，{{ user.nickName || user.name }}</h1>
        <div class="heading-actions">
          <el-button @click="router.push('/pan/files')"><WyIcon :d="iFolder" /><span>我的文件</span></el-button>
          <el-button v-if="canUpload" type="primary" @click="router.push('/pan/upload')"><WyIcon :d="iUpload" /><span>上传文件</span></el-button>
        </div>
      </header>

      <el-alert v-if="error" :title="error" type="error" :closable="false" show-icon><el-button link type="primary" @click="load">重新加载</el-button></el-alert>
      <el-alert v-if="renewalReminder" :title="renewalReminder.title" :description="`${renewalReminder.message} 到期时间：${renewalReminder.expiresAt}`" :type="renewalReminder.level" :closable="false" show-icon><el-button link type="primary" @click="router.push('/pan/billing')">查看套餐与续费</el-button></el-alert>

      <section class="overview" v-loading="loading" aria-label="空间统计">
        <article class="panel space-panel">
          <div class="panel-top"><span>空间用量</span><b v-if="quota?.storageBytes">{{ usage }}%</b></div>
          <p class="space-figure"><strong>{{ used.value }}</strong><em>{{ used.unit }}</em><span v-if="quota">{{ quota.storageBytes === 0 ? '容量不限' : `共 ${formatFileSize(quota.storageBytes)}` }}</span></p>
          <div class="space-meter-line" role="progressbar" aria-label="空间使用" :aria-valuenow="usage" aria-valuemin="0" aria-valuemax="100"><i :style="{ width: `${usage}%` }" :class="{ 'is-full': usage >= 90 }" /></div>
          <dl class="facts">
            <div><dt>可用空间</dt><dd>{{ available }}</dd></div>
            <div><dt>我的文件</dt><dd>{{ total === null ? '—' : `${total} 个` }}</dd></div>
            <div><dt>单文件上限</dt><dd>{{ quota ? (quota.maxFileBytes > 0 ? formatFileSize(quota.maxFileBytes) : '不限') : '—' }}</dd></div>
          </dl>
          <p v-if="quota?.reservedBytes" class="space-note">有文件正在上传，占用 {{ formatFileSize(quota.reservedBytes) }}</p>
        </article>

        <article class="panel plan-panel">
          <div class="panel-top"><span>当前套餐</span></div>
          <p class="plan-name">{{ summary?.membership?.planName || quota?.groupName || '我的空间' }}<el-tag v-if="quota" class="no-dot" size="small" :type="quota.paidEntitlement ? 'success' : 'info'">{{ quota.paidEntitlement ? '生效中' : '免费' }}</el-tag></p>
          <dl class="plan-facts">
            <div><dt>到期时间</dt><dd>{{ quota?.paidEntitlement ? (summary?.membership?.expiresAt ? formatPanTime(summary.membership.expiresAt, false) : '长期有效') : '不限期' }}</dd></div>
            <div v-if="canBilling"><dt>账户余额</dt><dd>{{ summary ? money(summary.balanceCents) : '—' }}</dd></div>
            <div><dt>在线预览</dt><dd>{{ quota ? (quota.canPreview ? '已开通' : '未开通') : '—' }}</dd></div>
          </dl>
          <el-button v-if="canBilling" class="plan-action" @click="router.push('/pan/billing')">{{ quota?.paidEntitlement ? '续费与扩容' : '升级空间' }}</el-button>
          <el-button v-else class="plan-action" @click="router.push('/account')">账号设置</el-button>
        </article>
      </section>

      <nav class="panel quick-links" aria-label="快捷入口">
        <router-link v-for="item in shortcuts" :key="item.path" :to="item.path"><i class="kind-tile"><WyIcon :d="item.icon" /></i><span><strong>{{ item.label }}</strong><small>{{ item.note }}</small></span></router-link>
      </nav>

      <section class="panel recent-panel">
        <header><h2>最近上传</h2><el-button link type="primary" @click="router.push('/pan/files')">查看全部<WyIcon :d="iRight" class="more-arrow" /></el-button></header>
        <el-skeleton v-if="loading && !recent.length" :rows="5" animated />
        <el-empty v-else-if="!recent.length" :description="error ? '暂时无法读取文件' : '还没有上传文件'" :image-size="80">
          <el-button v-if="canUpload && !error" type="primary" @click="router.push('/pan/upload')">上传第一个文件</el-button>
        </el-empty>
        <ul v-else class="recent-files">
          <li class="recent-head" aria-hidden="true"><span>文件名称</span><span>大小</span><span>可见范围</span><span>上传时间</span><span>状态</span></li>
          <li v-for="file in recent" :key="file.fileId">
            <router-link :to="`/pan/files?keyword=${encodeURIComponent(file.name)}`" class="recent-name"><FileTile :name="file.name" :size="40" /><strong :title="file.name">{{ file.name }}</strong></router-link>
            <span class="recent-size">{{ formatFileSize(file.byteSize) }}</span>
            <span class="recent-scope">{{ scopeLabel(file) }}</span>
            <time>{{ formatTime(file.createdAt) }}</time>
            <el-tag :type="fileStatus(file).type" size="small">{{ fileStatus(file).label }}</el-tag>
          </li>
        </ul>
      </section>
    </template>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import FileTile from '@/components/FileTile.vue'
import WyIcon from '@/components/WyIcon.vue'
import { iCode, iDownload, iFolder, iRight, iSettings, iShare, iTrash, iUpload, iReceipt } from '@/icons/line'
import useUserStore from '@/store/modules/user'
import auth from '@/plugins/auth'
import { fileStatus, formatFileSize, getPanFiles, getPanQuota, type PanFile, type PanQuota } from '@/api/pan'
import { billing, money, type BillingSummary, type RenewalReminder } from '@/api/pan-billing'
import { formatPanTime } from '@/utils/pan-time'

const user = useUserStore()
const router = useRouter()
const canList = computed(() => auth.hasPermi('pan:file:list'))
const canUpload = computed(() => auth.hasPermi('pan:file:upload') && quota.value?.canUpload !== false)
const canShare = computed(() => auth.hasPermi('pan:share:list'))
const canBilling = computed(() => auth.hasPermi('pan:billing:list'))
const quota = ref<PanQuota | null>(null)
const recent = ref<PanFile[]>([])
const total = ref<number | null>(null)
const loading = ref(false)
const error = ref('')
const renewalReminder = ref<RenewalReminder | null>(null)
const summary = ref<BillingSummary | null>(null)
const usage = computed(() => !quota.value?.storageBytes ? 0 : Math.min(100, Math.round((quota.value.usedBytes + quota.value.reservedBytes) / quota.value.storageBytes * 100)))
const available = computed(() => !quota.value ? '—' : quota.value.storageBytes === 0 ? '不限' : formatFileSize(Math.max(0, quota.value.storageBytes - quota.value.usedBytes - quota.value.reservedBytes)))
const used = computed(() => { const [value, unit = ''] = formatFileSize(quota.value?.usedBytes).split(' '); return { value, unit } })
const shortcuts = computed(() => [
  { path: '/pan/upload', label: '上传文件', note: '支持断点续传', icon: iUpload, show: canUpload.value },
  { path: '/pan/shares', label: '我的分享', note: '链接与提取码', icon: iShare, show: canShare.value },
  { path: '/pan/offline', label: '离线任务', note: '从链接保存文件', icon: iDownload, show: auth.hasPermi('pan:offline:list') },
  { path: '/pan/recycle', label: '回收站', note: '恢复误删文件', icon: iTrash, show: true },
  { path: '/pan/billing', label: '套餐与余额', note: '续费与扩容', icon: iReceipt, show: canBilling.value },
  { path: '/pan/api', label: '开放接口', note: '密钥与调用示例', icon: iCode, show: auth.hasPermi('pan:api:list') },
  { path: '/account', label: '账号设置', note: '资料与登录安全', icon: iSettings, show: true },
].filter(item => item.show).slice(0, 6))
const scopeLabel = (file: PanFile) => `${({ paused: '已暂停', private: '仅自己可见', hidden: '仅链接访问', public: '公开展示' } as Record<string, string>)[file.visibility || ''] || '—'}${file.passwordRequired ? ' · 需提取码' : ''}`
const formatTime = (value: string) => formatPanTime(value, false)

async function load() {
  if (!canList.value || loading.value) return
  loading.value = true
  error.value = ''
  const results = await Promise.allSettled([getPanQuota(), getPanFiles({ pageNum: 1, pageSize: 5 }), canBilling.value ? billing<BillingSummary>('get', 'summary') : Promise.resolve(null)])
  if (results[0].status === 'fulfilled') quota.value = results[0].value
  if (results[1].status === 'fulfilled') {
    recent.value = results[1].value.rows
    total.value = results[1].value.total
  }
  summary.value = results[2].status === 'fulfilled' && results[2].value ? results[2].value.data : null
  renewalReminder.value = summary.value?.renewalReminder || null
  const failed = results.slice(0, 2).find(result => result.status === 'rejected')
  if (failed?.status === 'rejected') error.value = failed.reason instanceof Error ? failed.reason.message : '加载失败，请重试'
  loading.value = false
}
onMounted(load)
</script>

<style scoped lang="scss">
.workspace { display: grid; gap: var(--wy-gap); }
.workspace > * { min-width: 0; }
#app .workspace > .el-alert { margin: 0; }
#app .workspace > .page-heading { display: flex; align-items: center; justify-content: space-between; gap: 16px; margin: 0; }
.heading-actions { display: flex; gap: 8px; }
.heading-actions .el-button { margin: 0; }
.panel { min-width: 0; border-radius: var(--wy-r-lg); background: var(--wy-surface); box-shadow: var(--wy-shadow); }
.overview { display: grid; grid-template-columns: minmax(0, 1fr) 340px; gap: var(--wy-gap); }
.space-panel, .plan-panel { display: flex; flex-direction: column; padding: 20px 22px; }
.panel-top { display: flex; justify-content: space-between; color: var(--wy-muted); font-size: 13px; line-height: 20px; }
.panel-top b { color: var(--wy-text); font-weight: 600; }
.space-figure { display: flex; align-items: baseline; gap: 6px; margin: 8px 0 0; line-height: 1.2; }
.space-figure strong { font-size: 34px; font-weight: 650; letter-spacing: -.02em; }
.space-figure em { font-size: 16px; font-style: normal; font-weight: 600; }
.space-figure span { margin-left: 6px; color: var(--wy-muted); font-size: 14px; }
.space-meter-line { height: 8px; margin: 16px 0 20px; overflow: hidden; border-radius: 8px; background: var(--wy-soft-strong); }
.space-meter-line i { display: block; min-width: 6px; height: 100%; border-radius: inherit; background: var(--wy-action); }
.space-meter-line i.is-full { background: var(--el-color-danger); }
.facts { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); margin: auto 0 0; padding-top: 16px; border-top: 1px solid var(--wy-line); }
.facts > div + div { padding-left: 20px; border-left: 1px solid var(--wy-line); }
dt { color: var(--wy-muted); font-size: 13px; line-height: 20px; }
dd { margin: 0; }
.facts dd { margin-top: 2px; font-size: 17px; font-weight: 600; line-height: 26px; white-space: nowrap; }
.space-note { margin: 12px 0 0; color: var(--wy-muted); font-size: 13px; }
.plan-name { display: flex; align-items: center; gap: 10px; margin: 8px 0 14px; font-size: 20px; font-weight: 650; line-height: 30px; }
.plan-facts { display: grid; gap: 9px; margin: 0 0 18px; }
.plan-facts > div { display: flex; justify-content: space-between; gap: 12px; font-size: 13.5px; line-height: 20px; }
.plan-facts dt { font-size: inherit; }
.plan-facts dd { font-weight: 500; }
.plan-action { width: 100%; margin-top: auto; }
.quick-links { display: grid; grid-auto-columns: minmax(0, 1fr); grid-auto-flow: column; gap: 4px; padding: 10px; }
.quick-links a { display: flex; align-items: center; gap: 12px; min-width: 0; padding: 12px; border-radius: 12px; color: var(--wy-text); transition: background .15s; }
.quick-links a:hover { background: var(--wy-soft); }
.quick-links a:hover .kind-tile { background: var(--wy-soft-strong); }
.quick-links a:focus-visible, .recent-name:focus-visible { outline: 2px solid var(--el-color-primary); outline-offset: -2px; }
.quick-links a > span { min-width: 0; }
.quick-links strong, .quick-links small { display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.quick-links strong { font-size: 14px; font-weight: 600; line-height: 20px; }
.quick-links small { color: var(--wy-muted); font-size: 12px; line-height: 18px; }
.recent-panel { padding: 16px 20px 10px; }
.recent-panel > header { display: flex; align-items: center; justify-content: space-between; gap: 12px; margin-bottom: 10px; }
.recent-panel h2 { margin: 0; }
.more-arrow { margin-left: 2px; font-size: 14px; }
.recent-files { margin: 0; padding: 0; list-style: none; }
.recent-files li { display: grid; grid-template-columns: minmax(0, 1fr) 100px 170px 150px 104px; align-items: center; gap: 16px; min-height: 60px; border-bottom: 1px solid var(--wy-line); color: var(--wy-muted); font-size: 13px; }
.recent-files li:last-child { border-bottom: 0; }
.recent-files .recent-head { min-height: 36px; padding: 0 12px; border: 0; border-radius: 10px; background: var(--wy-soft); font-size: 12.5px; }
.recent-files li:not(.recent-head) { padding: 0 12px; }
.recent-files .el-tag { justify-self: start; }
.recent-name { display: flex; align-items: center; gap: 12px; min-width: 0; border-radius: 10px; color: var(--wy-text); }
.recent-name strong { overflow: hidden; font-size: 14px; font-weight: 600; text-overflow: ellipsis; white-space: nowrap; }
.recent-name:hover strong { color: var(--wy-accent-ink); }
@media (max-width: 1280px) {
  .quick-links { grid-auto-flow: row; grid-template-columns: repeat(3, minmax(0, 1fr)); }
  .recent-files li { grid-template-columns: minmax(0, 1fr) 90px 140px 92px; }
  .recent-scope, .recent-head span:nth-child(3) { display: none; }
}
@media (max-width: 900px) { .overview { grid-template-columns: minmax(0, 1fr); } }
@media (max-width: 700px) {
  .workspace { --wy-gap: 12px; }
  .heading-actions { display: none; }
  .panel { border-radius: 16px; }
  .space-panel, .plan-panel { padding: 16px; }
  .space-figure strong { font-size: 30px; }
  .space-meter-line { margin: 12px 0 14px; }
  .facts { padding-top: 12px; }
  .facts > div + div { padding-left: 12px; }
  .facts dt { font-size: 12px; }
  .facts dd { font-size: 15px; line-height: 22px; }
  .plan-name { margin: 4px 0 10px; font-size: 18px; }
  .plan-facts { margin-bottom: 14px; }
  .quick-links { grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 2px; padding: 8px; }
  .quick-links a { flex-direction: column; gap: 7px; padding: 12px 4px; text-align: center; }
  .quick-links small { display: none; }
  .quick-links strong { font-size: 13px; font-weight: 500; }
  .recent-panel { padding: 14px 14px 4px; }
  .recent-panel > header { margin-bottom: 2px; }
  .recent-files .recent-head { display: none; }
  .recent-files li:not(.recent-head) { position: relative; grid-template-columns: auto auto minmax(0, 1fr) auto; gap: 0 6px; min-height: 0; padding: 12px 0; }
  .recent-name { display: contents; }
  .recent-name .file-tile { grid-row: 1 / 3; margin-right: 6px; }
  .recent-name strong { grid-column: 2 / -1; line-height: 22px; }
  .recent-files .recent-size { grid-column: 2; }
  .recent-files time { grid-column: 3; }
  .recent-files time::before { content: '· '; }
  .recent-files .el-tag { grid-column: 4; }
  .recent-size, .recent-files time { font-size: 12.5px; line-height: 22px; white-space: nowrap; }
}
@media (max-width: 360px) {
  .recent-name .file-tile { grid-row: 1 / 4; }
  .recent-files .el-tag { grid-row: 3; grid-column: 2 / -1; justify-self: start; margin-top: 4px; }
}
</style>
