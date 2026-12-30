<template>
  <div class="app-container workspace">
    <div class="workspace-heading">
      <div><h1>欢迎回来，{{ user.nickName || user.name }}</h1><p>上传、整理你的文件，随时查看处理状态。</p></div>
      <el-button v-if="canUpload" type="primary" :icon="Upload" @click="router.push('/pan/upload')">上传文件</el-button>
    </div>

    <el-alert v-if="!canList" title="当前账号尚未开通网盘权限" description="你可以在个人中心维护资料，或联系管理员开通文件功能。" type="info" :closable="false" show-icon />
    <el-button v-if="!canList" class="profile-link" @click="router.push('/account')">前往个人中心</el-button>

    <template v-else>
      <el-alert v-if="error" class="load-error" :title="error" type="error" :closable="false" show-icon>
        <el-button link type="primary" @click="load">重新加载</el-button>
      </el-alert>
      <el-alert v-if="renewalReminder" class="renewal-reminder" :title="renewalReminder.title" :description="`${renewalReminder.message} 到期时间：${renewalReminder.expiresAt}`" :type="renewalReminder.level" :closable="false" show-icon><el-button link type="primary" @click="router.push('/pan/billing')">查看套餐与续费</el-button></el-alert>
      <el-row :gutter="16" class="summary-row" v-loading="loading">
        <el-col :xs="24" :sm="8"><el-card shadow="never" class="summary-card"><span>我的文件</span><strong>{{ total === null ? '—' : total }}<small> 个</small></strong></el-card></el-col>
        <el-col :xs="24" :sm="8"><el-card shadow="never" class="summary-card"><span>我的已用空间</span><strong>{{ formatFileSize(quota?.usedBytes) }}</strong></el-card></el-col>
        <el-col :xs="24" :sm="8"><el-card shadow="never" class="summary-card"><span>我的可用空间</span><strong>{{ available }}</strong></el-card></el-col>
      </el-row>

      <el-row :gutter="16">
        <el-col :xs="24" :lg="16">
          <el-card shadow="never" class="recent-card">
            <template #header><div class="card-heading"><h2>最近上传</h2><el-button link type="primary" @click="router.push('/pan/files')">查看全部</el-button></div></template>
            <el-skeleton v-if="loading" :rows="4" animated />
            <el-empty v-else-if="!recent.length" :description="error ? '暂时无法读取文件' : '还没有上传文件'" :image-size="80">
              <el-button v-if="canUpload && !error" type="primary" @click="router.push('/pan/upload')">上传第一个文件</el-button>
            </el-empty>
            <div v-else class="recent-files">
              <div v-for="file in recent" :key="file.fileId" class="recent-file">
                <el-icon class="file-icon"><Document /></el-icon>
                <div class="file-copy"><strong :title="file.name">{{ file.name }}</strong><span>{{ formatFileSize(file.byteSize) }} · {{ formatTime(file.createdAt) }}</span></div>
                <el-tag :type="fileStatus(file).type" effect="light" size="small">{{ fileStatus(file).label }}</el-tag>
              </div>
            </div>
          </el-card>
        </el-col>
        <el-col :xs="24" :lg="8">
          <el-card shadow="never" class="space-card">
            <template #header><h2>{{ quota?.sharedSpace ? '我的共享池额度' : '我的长期空间' }}</h2></template>
            <div class="space-summary"><span>{{ quota?.groupName || '—' }}</span><span>{{ quota ? (quota.storageBytes === 0 ? '容量不限' : formatFileSize(quota.storageBytes)) : '—' }}</span></div>
            <el-progress :percentage="usage" :show-text="false" :stroke-width="8" />
            <el-alert v-if="quota?.sharedSpace" class="quota-warning" type="warning" :closable="false" show-icon title="文件由当前账号管理" description="可在我的文件中查看和管理已上传的文件。" />
            <el-alert v-else-if="quota?.paidEntitlement" class="quota-warning" type="success" :closable="false" show-icon title="付费个人长期空间" description="此空间为当前账号权益，不参与免费共享池的定期清理。" />
            <p class="space-note">我的文件已用 {{ formatFileSize(quota?.usedBytes) }}<template v-if="quota?.reservedBytes">，上传中 {{ formatFileSize(quota.reservedBytes) }}</template></p>
            <p class="space-note">单个文件最大 {{ formatFileSize(quota?.maxFileBytes) }}</p>
            <el-divider />
            <div class="quick-links">
              <el-button :icon="FolderOpened" @click="router.push('/pan/files')">我的文件</el-button>
              <el-button :icon="Delete" @click="router.push('/pan/recycle')">回收站</el-button>
              <el-button :icon="User" @click="router.push('/account')">个人中心</el-button>
              <el-button v-if="canManage" :icon="Setting" @click="router.push('/manage/files')">文件管理</el-button>
            </div>
          </el-card>
          <el-alert class="safety-note" title="文件保存后进入后台检测" description="上传成功后可在文件列表查看检测状态。" type="info" :closable="false" show-icon />
        </el-col>
      </el-row>
    </template>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { Delete, Document, FolderOpened, Setting, Upload, User } from '@element-plus/icons-vue'
import useUserStore from '@/store/modules/user'
import auth from '@/plugins/auth'
import { fileStatus, formatFileSize, getPanFiles, getPanQuota, type PanFile, type PanQuota } from '@/api/pan'
import { billing, type BillingSummary, type RenewalReminder } from '@/api/pan-billing'
import { formatPanTime } from '@/utils/pan-time'

const user = useUserStore()
const router = useRouter()
const canList = computed(() => auth.hasPermi('pan:file:list'))
const canUpload = computed(() => auth.hasPermi('pan:file:upload') && quota.value?.canUpload !== false)
const canManage = computed(() => auth.hasPermi('pan:manage:file:list'))
const canBilling = computed(() => auth.hasPermi('pan:billing:list'))
const quota = ref<PanQuota | null>(null)
const recent = ref<PanFile[]>([])
const total = ref<number | null>(null)
const loading = ref(false)
const error = ref('')
const renewalReminder = ref<RenewalReminder | null>(null)
const usage = computed(() => !quota.value?.storageBytes ? 0 : Math.min(100, Math.round((quota.value.usedBytes + quota.value.reservedBytes) / quota.value.storageBytes * 100)))
const available = computed(() => !quota.value ? '—' : quota.value.storageBytes === 0 ? '不限' : formatFileSize(Math.max(0, quota.value.storageBytes - quota.value.usedBytes - quota.value.reservedBytes)))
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
  renewalReminder.value = results[2].status === 'fulfilled' && results[2].value ? results[2].value.data.renewalReminder : null
  const failed = results.slice(0, 2).find(result => result.status === 'rejected')
  if (failed?.status === 'rejected') error.value = failed.reason instanceof Error ? failed.reason.message : '加载失败，请重试'
  loading.value = false
}
onMounted(load)
</script>

<style scoped lang="scss">
.workspace { color: var(--el-text-color-primary); }
.workspace-heading { display: flex; justify-content: space-between; align-items: center; gap: 16px; margin-bottom: 24px; }
h1 { margin: 0 0 10px; font-size: 24px; font-weight: 600; }
h2 { margin: 0; font-size: 16px; font-weight: 600; }
.workspace-heading p, .space-note { color: var(--el-text-color-secondary); font-size: 14px; line-height: 1.7; margin: 0; }
.load-error, .renewal-reminder, .summary-row, .recent-card, .space-card { margin-bottom: 18px; }
.summary-card { height: 110px; }
.summary-card span { display: block; color: var(--el-text-color-secondary); font-size: 14px; margin-bottom: 14px; }
.summary-card strong { font-size: 26px; font-weight: 600; }
.summary-card small { font-size: 14px; font-weight: 400; }
.card-heading, .space-summary { display: flex; justify-content: space-between; align-items: center; gap: 12px; }
.space-summary { margin-bottom: 16px; font-size: 14px; }
.space-note { margin-top: 12px; }
.quota-warning { margin-top: 14px; }
.recent-file { display: flex; gap: 12px; align-items: center; padding: 16px 0; border-bottom: 1px solid var(--el-border-color-lighter); }
.recent-file:last-child { border-bottom: 0; }
.file-icon { font-size: 25px; color: var(--el-color-primary); flex-shrink: 0; }
.file-copy { min-width: 0; flex: 1; }
.file-copy strong { display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 14px; font-weight: 500; }
.file-copy span { display: block; margin-top: 7px; font-size: 12px; color: var(--el-text-color-secondary); }
.quick-links { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; }
.quick-links .el-button { margin-left: 0; }
.safety-note { margin-bottom: 18px; }
.profile-link { margin-top: 16px; }
@media (max-width: 767px) {
  .workspace-heading { align-items: flex-start; flex-direction: column; margin-bottom: 18px; }
  h1 { font-size: 22px; }
  .summary-card { margin-bottom: 12px; height: 94px; }
  .summary-card span { margin-bottom: 8px; }
  .summary-row { margin-bottom: 4px; }
}
</style>
