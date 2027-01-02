<template>
  <div class="app-container moderation-page">
    <header class="page-heading"><div><h1>安全审核</h1><p>核对文件风险、处理申诉，所有人工决定均保留审核记录。</p></div></header>
    <el-alert v-if="error" :title="error" type="error" :closable="false" show-icon />
    <section v-if="overview" class="stat-strip" aria-label="审核概况"><button v-for="item in summaryItems" :key="item.status" type="button" :class="{ 'is-active': tab === 'files' && status === item.status }" @click="filterStatus(item.status)"><span>{{ item.label }}</span><strong>{{ countStatus(item.status) }}</strong></button></section>
    <el-tabs v-model="tab" class="page-tabs" @tab-change="switchTab">
      <el-tab-pane label="文件审核" name="files" /><el-tab-pane label="检测记录" name="scans" /><el-tab-pane label="申诉复核" name="appeals" /><el-tab-pane v-if="canConfig" label="规则与配置" name="config" />
    </el-tabs>
    <section v-if="tab !== 'config'" class="list-card" :class="{ 'has-selection': tab === 'files' && selectedIds.length }">
      <form class="list-tools" @submit.prevent>
        <el-input v-if="tab !== 'appeals'" v-model="keyword" class="tools-search" placeholder="名称、编号、hash、描述或规则" aria-label="综合检索" clearable maxlength="180" enterkeyhint="search" @keyup.enter="search" @clear="search"><template #prefix><WyIcon :d="iSearch" /></template></el-input>
        <el-select v-model="status" clearable placeholder="全部状态" aria-label="审核状态" @change="statusChanged"><template v-if="tab === 'appeals'"><el-option label="等待复核" value="pending" /><el-option label="申诉通过" value="approved" /><el-option label="申诉驳回" value="rejected" /></template><template v-else><el-option v-for="item in securityOptions" :key="item.value" :label="item.label" :value="item.value" /></template></el-select>
        <el-select v-if="tab === 'files'" v-model="sort" aria-label="审核文件排序" @change="sortChanged"><el-option label="最近上传" value="latest" /><el-option label="最近30天下载最多" value="recent_downloads" /><el-option label="队列：下一个优先" value="queue_next" /><el-option label="队列：最后一个优先" value="queue_last" /></el-select>
        <el-button v-if="tab !== 'appeals'" :aria-expanded="advancedFilters" @click="advancedFilters = !advancedFilters">{{ advancedFilters ? '收起筛选' : '更多筛选' }}<i v-if="advancedFilterActive" class="filter-dot" /></el-button>
        <div class="tools-end"><el-button link type="primary" @click="reset">重置</el-button><button class="icon-btn" type="button" aria-label="刷新" title="刷新" :disabled="loading" @click="refresh"><WyIcon :d="iRefresh" /></button></div>
      </form>
      <div v-if="tab !== 'appeals' && advancedFilters" class="more-filters">
        <label><span>来源</span><el-select v-model="source" clearable placeholder="全部来源"><el-option v-for="item in sourceOptions" :key="item.value" :label="item.label" :value="item.value" /></el-select></label>
        <div><span>风险</span><div class="risk-range"><el-input-number v-model="riskMin" :min="0" :max="1" :step="0.1" :precision="1" controls-position="right" placeholder="最低" aria-label="最低风险" /><i>—</i><el-input-number v-model="riskMax" :min="0" :max="1" :step="0.1" :precision="1" controls-position="right" placeholder="最高" aria-label="最高风险" /></div></div>
        <div class="date-filter"><span>检测时间</span><el-date-picker v-model="dateRange" type="daterange" value-format="YYYY-MM-DD" range-separator="至" start-placeholder="开始日期" end-placeholder="结束日期" /></div>
        <el-button type="primary" @click="search">应用筛选</el-button>
      </div>
      <div v-if="tab === 'files' && canReview && files.length" class="pick-row" :class="{ 'is-picked': selectedIds.length }">
        <el-checkbox :model-value="pageSelected" :indeterminate="selectedIds.length > 0 && !pageSelected" @change="togglePage">{{ selectedIds.length ? `已选 ${selectedIds.length} 个文件` : '选择本页' }}</el-checkbox>
        <div v-if="selectedIds.length"><el-button link type="primary" @click="selectedIds=[]">清空</el-button><el-button size="small" type="primary" @click="openBatchReview">批量审核</el-button></div>
      </div>
      <div v-loading="loading" class="row-list">
        <template v-if="tab === 'files'">
          <el-empty v-if="!files.length" :description="emptyLabel" :image-size="72" />
          <article v-for="file in files" :key="file.fileId" class="row-item file-row">
            <el-checkbox v-if="canReview" :model-value="selectedIds.includes(file.fileId)" :aria-label="`选择 ${file.name}`" @change="value => toggleFile(file.fileId, !!value)" />
            <FileTile :name="file.name" :size="42" />
            <div class="row-main"><strong :title="file.name">{{ file.name }}</strong><p :title="`文件编号 ${file.fileId}`">{{ formatFileSize(file.byteSize) }} · 用户 {{ file.userId ?? '游客' }} · {{ displayTime(file.createdAt) }}<template v-if="file.queueRank"> · 当前队列第 {{ file.queueRank }} 位</template></p><p class="file-summary" :title="moderationDescription(file.securitySummary?.description)">{{ moderationDescription(file.securitySummary?.description) }}</p></div>
            <el-tag size="small" :type="fileStatus(file).type">{{ fileStatus(file).label }}</el-tag>
            <div class="row-side"><template v-if="canReview"><el-button link type="primary" @click="openPreview(file)">预览</el-button></template><el-button link type="primary" @click="openPublicDetail(file)">详情页</el-button><template v-if="canReview"><el-button link type="success" :loading="busyId === file.fileId" @click="quickReview(file, 'approve')">通过</el-button><el-button link type="danger" :loading="busyId === file.fileId" @click="confirmBlock(file)">封禁</el-button></template><RowMenu :items="fileItems" :label="`${file.name} 的更多操作`" @select="key => key === 'rescan' ? rescan(file) : openEvidence(file.fileId, file.name)" /></div>
          </article>
        </template>
        <template v-else-if="tab === 'scans'">
          <el-empty v-if="!scans.length" :description="emptyLabel" :image-size="72" />
          <article v-for="scan in scans" :key="scan.scanId" class="row-item is-stack">
            <FileTile :name="scan.fileName || ''" :size="42" />
            <div class="row-main"><div class="row-title"><strong :title="scan.fileName || ''">{{ scan.fileName || `检测 #${scan.scanId}` }}</strong><el-tag size="small" :type="statusTag(scan.status).type">{{ statusTag(scan.status).label }}</el-tag></div><p class="file-summary">{{ moderationDescription(scan.description || scan.reason) }}</p><p :title="`${scan.fileId}${scan.md5 ? ` · MD5 ${scan.md5}` : ''}`">{{ sourceLabel(scan.source) }}{{ scan.provider ? ` · ${scan.provider}` : '' }} · 风险 {{ Number(scan.riskScore).toFixed(2) }} · {{ displayTime(scan.createdAt) }}</p></div>
            <div class="row-side"><el-button link type="primary" @click="showScan(scan)">查看证据</el-button></div>
          </article>
        </template>
        <template v-else>
          <el-empty v-if="!appeals.length" :description="emptyLabel" :image-size="72" />
          <article v-for="appeal in appeals" :key="appeal.appealId" class="row-item is-top is-stack">
            <FileTile :name="appeal.name || ''" :size="42" />
            <div class="row-main"><div class="row-title"><strong :title="appeal.name || ''">{{ appeal.name || '文件已删除' }}</strong><el-tag size="small" :type="appealStatus(appeal.status).type">{{ appealStatus(appeal.status).label }}</el-tag></div><p>申诉 #{{ appeal.appealId }} · 用户 {{ appeal.userId }} · {{ displayTime(appeal.createdAt) }}</p><p class="row-text">{{ appeal.reason }}</p><div class="appeal-security"><SecuritySummary :summary="appeal.securitySummary" compact quiet /></div><p v-if="appeal.reviewNote" class="row-text">复核说明：{{ appeal.reviewNote }}</p></div>
            <div class="row-side"><template v-if="canReview && appeal.status === 'pending'"><el-button type="primary" size="small" @click="openAppealReview(appeal)">处理申诉</el-button></template><span v-else class="cell-muted">{{ displayTime(appeal.reviewedAt) }}</span><RowMenu :items="appealItems(appeal)" :disabled="downloading === appeal.fileId" :label="`申诉 ${appeal.appealId} 的更多操作`" @select="key => key === 'download' ? reviewDownload({ fileId: appeal.fileId, name: appeal.name || appeal.fileId }) : openEvidence(appeal.fileId, appeal.name || appeal.fileId)" /></div>
          </article>
        </template>
      </div>
      <div v-if="total" class="pagination"><span class="secondary">共 {{ total }} 条</span><el-select v-model="pageSize" aria-label="每页数量" @change="search"><el-option v-for="size in [5,10,20,50,100,200]" :key="size" :value="size" :label="`${size} 条/页`" /></el-select><el-pagination v-model:current-page="page" hide-on-single-page :page-size="pageSize" :total="total" :pager-count="5" layout="prev, pager, next, jumper" @current-change="load" /></div>
    </section>
    <div v-else v-loading="loading" class="config-content">
      <el-card shadow="never"><template #header><div class="card-title"><strong>本地审核规则</strong><el-button type="primary" :icon="Plus" @click="openRule()">新增规则</el-button></div></template>
        <p class="secondary">命中已启用规则的文件审核未通过。</p><el-empty v-if="!rules.length" description="尚未添加自定义规则，内置风险检查仍然生效" :image-size="70" />
        <article v-for="rule in rules" :key="rule.ruleId" class="row-item"><div class="row-main"><strong>{{ rule.title }}</strong><p>{{ matchLabels[rule.matchType] }}：{{ rule.matchValue }} · 未通过</p></div><el-tag :type="rule.enabled ? 'success' : 'info'">{{ rule.enabled ? '已启用' : '已停用' }}</el-tag><div class="row-side"><el-button link type="primary" @click="openRule(rule)">编辑</el-button><el-button link type="danger" :loading="deletingRule === rule.ruleId" @click="removeRule(rule)">删除</el-button></div></article>
      </el-card>
      <el-card v-if="config" shadow="never"><template #header><strong>模型审核设置</strong></template>
        <el-alert class="notice" title="检测服务暂时不可用时会自动重试。连续五次没有新进展，审核以未通过结案。" type="info" :closable="false" show-icon />
        <el-form label-position="top" :disabled="!canSaveAi || savingConfig">
          <el-form-item label="启用模型审核"><el-switch v-model="ai.enabled" /></el-form-item>
          <div v-for="(provider, index) in ai.providers" :key="index" class="provider-card">
            <div class="card-title"><strong>审核接口 {{ index + 1 }}</strong><el-button v-if="canSaveAi" link type="danger" @click="ai.providers.splice(index, 1)">移除</el-button></div>
            <div class="form-grid"><el-form-item label="接口编号"><el-input v-model="provider.code" maxlength="64" :disabled="provider.apiKey === '********'" placeholder="例如 primary" /></el-form-item><el-form-item label="模型名称"><el-input v-model="provider.model" maxlength="160" placeholder="模型提供方指定的名称" /></el-form-item></div>
            <el-form-item label="接口地址"><el-input v-model="provider.endpoint" maxlength="1000" placeholder="https://.../v1/chat/completions" /></el-form-item>
            <el-form-item label="API 密钥"><el-input v-model="provider.apiKey" type="password" show-password autocomplete="new-password" maxlength="4096" placeholder="点击眼睛查看真实密钥；留空保留原值" /></el-form-item>
            <div class="form-grid"><el-form-item label="优先级（较高者优先）"><el-input-number v-model="provider.weight" :min="0" :max="1000" /></el-form-item><el-form-item label="请求超时（秒）"><el-input-number v-model="provider.timeoutSeconds" :min="5" :max="300" /></el-form-item><el-form-item label="启用内容审核"><el-switch v-model="provider.enabled" /></el-form-item><el-form-item label="罕见格式联网检索"><el-switch v-model="provider.webSearch" /></el-form-item><el-form-item label="启用音频转写"><el-switch v-model="provider.transcriptionEnabled" /></el-form-item></div>
            <p v-if="provider.webSearch" class="secondary">仅在格式未知或较少见时请求该模型接口的联网搜索能力；搜索资料用于理解格式，不会替代本文件的内容证据。</p>
            <div v-if="provider.transcriptionEnabled" class="form-grid transcription-grid"><el-form-item label="音频转写接口"><el-input v-model="provider.transcriptionEndpoint" maxlength="1000" placeholder="https://.../audio/transcriptions" /></el-form-item><el-form-item label="音频转写模型"><el-input v-model="provider.transcriptionModel" maxlength="160" placeholder="例如 gpt-4o-mini-transcribe 或 glm-asr-2512" /></el-form-item></div>
            <p v-if="provider.transcriptionEnabled" class="secondary">转写接口必须真实接收 multipart 音频；拒答、未收到附件或空壳响应不会被当作检测成功。</p>
          </div>
          <el-button v-if="canSaveAi" :icon="Plus" :disabled="ai.providers.length >= 16" @click="addProvider">添加审核接口</el-button>
          <template v-if="fallback"><el-divider content-position="left">备用审核接口</el-divider><el-form-item label="备用接口地址"><el-input v-model="fallback.endpoint" maxlength="1000" /></el-form-item><div class="form-grid"><el-form-item label="备用模型"><el-input v-model="fallback.model" maxlength="160" /></el-form-item><el-form-item label="备用 API 密钥"><el-input v-model="fallback.apiKey" type="password" show-password autocomplete="new-password" maxlength="4096" /></el-form-item></div></template>
        </el-form>
        <p class="secondary">同时检测 1 个文件；视频最多抽取 {{ config.maxVideoFrames }} 帧；ClamAV 单文件检查上限 {{ formatFileSize(config.clamavMaxBytes) }}。未完成扫描会如实记录，不能作为安全通过依据。</p>
        <el-alert v-if="configError" class="notice" :title="configError" type="error" :closable="false" show-icon />
        <el-button v-if="canSaveAi" type="primary" :loading="savingConfig" @click="saveConfig">保存模型设置</el-button><p v-else class="secondary">接口密钥与模型设置由超级管理员维护。</p>
        <section class="provider-tests"><div class="card-title"><div><strong>接口功能测试</strong><p class="secondary">只发送固定无害样本；仅留存协议、耗时、结构化结论或错误码，不保存密钥、地址和原始响应。</p></div><el-button v-if="canSaveAi" :loading="testingProvider === 'chain'" @click="runProviderTest('chain')">按生产顺序测试</el-button></div><div v-if="canSaveAi" class="provider-test-actions"><el-button v-for="provider in enabledProviders" :key="provider.code" size="small" :loading="testingProvider === provider.code" @click="runProviderTest('single', provider.code)">测试 {{ provider.code }}</el-button></div><el-empty v-if="!config.providerTests?.length" description="尚无接口测试记录" :image-size="60" /><article v-for="item in config.providerTests" :key="item.testId" class="test-row"><el-tag :type="item.status === 'success' ? 'success' : 'danger'">{{ item.status === 'success' ? '通过' : '失败' }}</el-tag><div class="record-main"><strong>{{ item.providerCode }} · {{ item.protocol }}</strong><p class="secondary">{{ item.latencyMs }} ms · {{ item.status === 'success' ? `${item.decisionStatus} / 风险 ${Number(item.riskScore).toFixed(2)}` : item.errorCode }} · {{ displayTime(item.createdAt) }}</p><p v-if="item.description" class="scan-reason">{{ item.description }}</p></div></article></section>
      </el-card>
    </div>

    <ManagementFileDetail :management="true" v-model="detailVisible" :file="detailFile" @review="reviewFromPreview" />

    <el-dialog v-model="reviewVisible" title="处理文件申诉" width="min(560px, calc(100vw - 32px))" :close-on-click-modal="!reviewBusy" :close-on-press-escape="!reviewBusy" :show-close="!reviewBusy">
      <p class="dialog-filename">{{ reviewName }}</p><el-alert v-if="reviewError" class="notice" :title="reviewError" type="error" :closable="false" show-icon />
      <el-form label-position="top" @submit.prevent="submitReview"><el-form-item label="复核决定"><el-radio-group v-model="appealDecision"><el-radio value="approved">申诉通过，解除限制</el-radio><el-radio value="rejected">驳回申诉</el-radio></el-radio-group></el-form-item><el-form-item label="复核说明（选填）"><el-input v-model="reviewReason" type="textarea" :rows="4" :maxlength="1000" show-word-limit placeholder="不填写时由系统自动记录处理结果" /></el-form-item></el-form>
      <template #footer><el-button :disabled="reviewBusy" @click="reviewVisible = false">取消</el-button><el-button :type="isApproval ? 'primary' : 'danger'" :loading="reviewBusy" @click="submitReview">确认{{ isApproval ? '通过' : '驳回' }}</el-button></template>
    </el-dialog>

    <el-dialog v-model="batchVisible" title="批量审核文件" width="min(580px, calc(100vw - 32px))" :close-on-click-modal="!batchBusy" :close-on-press-escape="!batchBusy" :show-close="!batchBusy">
      <el-alert :title="`将处理已选的 ${selectedIds.length} 个文件。每个结果独立记录，失败项不会掩盖已成功项。`" type="info" :closable="false" show-icon class="notice" />
      <el-alert v-if="batchError" :title="batchError" type="error" :closable="false" show-icon class="notice" />
      <el-form label-position="top" @submit.prevent="submitBatchReview">
        <el-form-item label="处理方式"><el-radio-group v-model="batchAction"><el-radio value="approve">审核通过</el-radio><el-radio value="block">封禁</el-radio><el-radio value="rescan">重新检测</el-radio></el-radio-group></el-form-item>
        <el-form-item label="操作说明（选填）"><el-input v-model="batchReason" type="textarea" :rows="3" maxlength="1000" show-word-limit placeholder="不填写时由系统自动记录操作类型" /></el-form-item>
      </el-form>
      <template #footer><el-button :disabled="batchBusy" @click="batchVisible=false">取消</el-button><el-button type="primary" :loading="batchBusy" @click="submitBatchReview">确认批量处理</el-button></template>
    </el-dialog>

    <el-dialog v-model="evidenceVisible" title="检测证据" width="min(800px, calc(100vw - 32px))"><p class="dialog-filename">{{ evidenceName }}</p><el-alert v-if="evidenceError" :title="evidenceError" type="error" :closable="false" show-icon /><div v-loading="evidenceLoading" class="evidence-list"><el-empty v-if="!evidenceLoading && !evidenceRows.length" description="尚无检测结果，文件可能仍在排队" :image-size="70" /><article v-for="scan in evidenceRows" :key="scan.scanId" class="record"><div class="card-title"><strong>{{ statusTag(scan.status).label }}</strong><span class="secondary">{{ displayTime(scan.createdAt) }}</span></div><p class="scan-reason">{{ moderationDescription(scan.description || scan.reason) }}</p><p v-if="scan.description && scan.reason && scan.description !== scan.reason" class="review-note">内部判定依据：{{ moderationDescription(scan.reason) }}</p><p class="secondary">{{ sourceLabel(scan.source) }} · 风险分数 {{ Number(scan.riskScore).toFixed(2) }}<template v-if="scan.reviewerId"> · 审核人 {{ scan.reviewerId }}</template></p><p class="security-scope"><strong>检测范围：</strong>{{ scan.coverage || '未单独记录' }}<br><strong>结果边界：</strong>{{ scan.limitations || '未单独记录' }}</p><ol v-if="scan.evidenceTimeline?.length" class="timeline"><li v-for="item in scan.evidenceTimeline" :key="item.order"><span>{{ evidenceKind(item.kind) }}</span><p>{{ item.summary }}</p></li></ol><details><summary>展开原始检测依据与抽样范围</summary><pre>{{ prettyEvidence(scan.evidenceJson) }}</pre></details></article></div><p v-if="evidenceRows.length === 100" class="secondary">显示最近 100 条记录，可在检测记录页继续查阅。</p></el-dialog>

    <el-dialog v-model="ruleVisible" :title="ruleId ? '编辑审核规则' : '新增审核规则'" width="min(560px, calc(100vw - 32px))" :close-on-click-modal="!ruleBusy" :close-on-press-escape="!ruleBusy" :show-close="!ruleBusy">
      <el-alert v-if="ruleError" class="notice" :title="ruleError" type="error" :closable="false" show-icon /><el-form label-position="top" @submit.prevent="submitRule"><div class="form-grid"><el-form-item label="规则编号" required><el-input v-model="ruleForm.code" maxlength="64" placeholder="字母、数字和下划线" /></el-form-item><el-form-item label="规则名称" required><el-input v-model="ruleForm.title" maxlength="100" /></el-form-item></div><el-form-item label="匹配范围"><el-select v-model="ruleForm.matchType"><el-option v-for="(label, value) in matchLabels" :key="value" :label="label" :value="value" /></el-select></el-form-item><el-form-item label="匹配内容" required><el-input v-model="ruleForm.matchValue" maxlength="200" :placeholder="ruleForm.matchType === 'extension' ? '例如 exe，不含句点' : '输入需要匹配的文字'" /></el-form-item><el-form-item label="匹配后的处理"><el-radio-group v-model="ruleForm.action"><el-radio value="blocked">封禁</el-radio></el-radio-group></el-form-item><el-form-item label="启用规则"><el-switch v-model="ruleForm.enabled" /></el-form-item></el-form><template #footer><el-button :disabled="ruleBusy" @click="ruleVisible = false">取消</el-button><el-button type="primary" :loading="ruleBusy" @click="submitRule">保存规则</el-button></template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { ElMessage, ElMessageBox } from 'element-plus'
import { Plus } from '@element-plus/icons-vue'
import FileTile from '@/components/FileTile.vue'
import WyIcon from '@/components/WyIcon.vue'
import RowMenu, { type RowMenuItem } from '@/components/RowMenu.vue'
import { iDownload, iRefresh, iSearch, iShield } from '@/icons/line'
import useUserStore from '@/store/modules/user'
import SecuritySummary from '@/components/SecuritySummary.vue'
import ManagementFileDetail from '@/components/ManagementFileDetail.vue'
import { fileStatus, formatFileSize, type PanFile } from '@/api/pan'
import { moderationDescription } from '@/utils/security-status'
import { getModerationOverview, getModerationFiles, getScans, getAppeals, getModerationConfig, getModerationRules, reviewFile, reviewFilesBatch, reviewAppeal, downloadReview, saveModerationRule, deleteModerationRule, saveAiConfig, testModerationProviders, appealStatus, displayTime, errorMessage, type AiConfig, type AiProvider, type Appeal, type Scan, type RuleInput, type ModerationRule, type ModerationConfig, type Overview } from '@/api/pan-moderation'

const user = useUserStore()
const hasPermission = (permission: string) => user.permissions.includes('*:*:*') || user.permissions.includes(permission)
const canReview = computed(() => hasPermission('pan:manage:moderation:review'))
const canConfig = computed(() => hasPermission('pan:manage:moderation:config'))
const canSaveAi = computed(() => Number(user.id) === 1 && hasPermission('pan:integration:config:edit'))
const tab = ref('files'), loading = ref(false), error = ref(''), keyword = ref(''), status = ref('queued'), sort = ref<'latest' | 'recent_downloads' | 'queue_next' | 'queue_last'>('latest'), source = ref(''), riskMin = ref<number>(), riskMax = ref<number>(), dateRange = ref<string[]>([]), page = ref(1), pageSize = ref(10), total = ref(0)
const files = ref<PanFile[]>([]), scans = ref<Scan[]>([]), appeals = ref<Appeal[]>([]), rules = ref<ModerationRule[]>([]), overview = ref<Overview | null>(null)
const advancedFilters = ref(false)
const advancedFilterActive = computed(() => !!source.value || riskMin.value != null || riskMax.value != null || !!dateRange.value?.length)
const selectedIds = ref<string[]>([])
const pageSelected = computed(() => files.value.length > 0 && files.value.every(file => selectedIds.value.includes(file.fileId)))
function togglePage(value: boolean | string | number) {
  const pageIds = files.value.map(file => file.fileId)
  selectedIds.value = value ? [...new Set([...selectedIds.value, ...pageIds])].slice(0, 200) : selectedIds.value.filter(id => !pageIds.includes(id))
}
function toggleFile(id: string, selected: boolean) { selectedIds.value = selected ? [...new Set([...selectedIds.value, id])].slice(0, 200) : selectedIds.value.filter(value => value !== id) }
const summaryItems = [{ status: 'pending', label: '待检测' }, { status: 'processing', label: '检测中' }, { status: 'blocked', label: '未通过' }]
const securityOptions = [{ value: 'passed', label: '已通过（含人工）' }, { value: 'detecting', label: '正在检测' }, { value: 'queued', label: '审核中（全部未结案）' }, { value: 'retry_wait', label: '检测异常' }, ...summaryItems.map(item => ({ value: item.status, label: item.label })), { value: 'normal', label: '检测通过' }, { value: 'approved', label: '人工通过' }]
const emptyLabel = computed(() => error.value ? '加载失败，请刷新重试' : '没有符合条件的记录')
const statusTag = (securityStatus: string) => fileStatus({ securityStatus, deletedAt: null } as PanFile)
const sourceLabels: Record<string, string> = { system: '检测失败记录', policy: '自动访问策略', manual: '人工复核', local: '本地检测', clamav: '病毒检测', ai: '模型检测', rule: '规则检测', legacy: '旧系统记录' }
const sourceOptions = [{ value: 'policy', label: '自动访问策略' }, { value: 'manual', label: '人工复核' }, { value: 'local', label: '本地检测' }, { value: 'clamav', label: '病毒检测' }, { value: 'ai', label: '模型检测' }, { value: 'rule', label: '规则检测' }, { value: 'legacy', label: '旧系统记录' }]
const sourceLabel = (source: string) => sourceLabels[source] || source
const countStatus = (value: string) => Number(overview.value?.files.find(item => item.status === value)?.total || 0)
const fileItems = computed<RowMenuItem[]>(() => [{ key: 'evidence', label: '检测证据', icon: iShield }, ...(canReview.value ? [{ key: 'rescan', label: '重新检测', icon: iRefresh }] : [])])
const appealItems = (appeal: Appeal): RowMenuItem[] => [{ key: 'evidence', label: '文件检测记录', icon: iShield }, ...(canReview.value && appeal.status === 'pending' ? [{ key: 'download', label: '审查下载', icon: iDownload }] : [])]
const matchLabels = { extension: '扩展名', filename: '文件名', text: '文件文字' }
let revision = 0
async function load() {
  const current = ++revision; loading.value = true; error.value = ''
  const query = { pageNum: page.value, pageSize: pageSize.value, status: status.value, sort: sort.value, source: source.value, riskMin: riskMin.value, riskMax: riskMax.value, dateFrom: dateRange.value?.[0], dateTo: dateRange.value?.[1] }
  try {
    if (tab.value === 'config') {
      config.value = null
      const [settings, list] = await Promise.all([getModerationConfig(), getModerationRules()])
      if (current === revision) { config.value = settings; ai.value = settings.ai ? structuredClone(settings.ai) : { enabled: false, providers: [] }; ai.value.providers ||= []; rules.value = list.rows }
    } else if (tab.value === 'files') { const result = await getModerationFiles({ ...query, keyword: keyword.value }); if (current === revision) { files.value = result.rows; total.value = Number(result.total) } }
    else if (tab.value === 'scans') { const result = await getScans({ ...query, keyword: keyword.value }); if (current === revision) { scans.value = result.rows; total.value = Number(result.total) } }
    else { const result = await getAppeals({ ...query, scope: 'all' }); if (current === revision) { appeals.value = result.rows; total.value = Number(result.total) } }
  } catch (failure) { if (current === revision) { error.value = errorMessage(failure); files.value = []; scans.value = []; appeals.value = []; total.value = 0 } }
  finally { if (current === revision) loading.value = false }
}
async function refresh() { await load(); try { overview.value = await getModerationOverview() } catch (failure) { overview.value = null; if (!error.value) error.value = errorMessage(failure) } }
function search() { page.value = 1; void load() }
function statusChanged() { if (status.value !== 'queued' && ['queue_next', 'queue_last'].includes(sort.value)) sort.value = 'latest'; search() }
function sortChanged() { if (['queue_next', 'queue_last'].includes(sort.value)) status.value = 'queued'; search() }
function reset() { keyword.value = ''; status.value = ''; sort.value = 'latest'; source.value = ''; riskMin.value = undefined; riskMax.value = undefined; dateRange.value = []; search() }
function switchTab() { keyword.value = ''; sort.value = 'latest'; source.value = ''; riskMin.value = undefined; riskMax.value = undefined; dateRange.value = []; status.value = tab.value === 'files' ? 'queued' : tab.value === 'appeals' ? 'pending' : ''; search() }
function filterStatus(value: string) { tab.value = 'files'; keyword.value = ''; status.value = value; sort.value = 'latest'; search() }

const reviewVisible = ref(false), reviewBusy = ref(false)
const reviewId = ref(''), reviewName = ref(''), reviewReason = ref(''), reviewError = ref(''), appealDecision = ref<'approved' | 'rejected'>('rejected')
const isApproval = computed(() => appealDecision.value === 'approved')
function resetReview() { reviewReason.value = ''; reviewError.value = ''; reviewVisible.value = true }
function openAppealReview(appeal: Appeal) { reviewId.value = String(appeal.appealId); reviewName.value = appeal.name || appeal.fileId; appealDecision.value = 'rejected'; resetReview() }
async function submitReview() {
  if (reviewBusy.value) return
  reviewBusy.value = true; reviewError.value = ''
  try { await reviewAppeal(Number(reviewId.value), appealDecision.value, reviewReason.value.trim(), false); ElMessage.success('申诉决定已保存'); reviewVisible.value = false; await refresh() }
  catch (failure) { reviewError.value = errorMessage(failure) }
  finally { reviewBusy.value = false }
}
const busyId = ref(''), downloading = ref('')
const detailVisible = ref(false), detailFile = ref<PanFile | null>(null)
function openPreview(file: PanFile) { detailFile.value = file; detailVisible.value = true }
function openPublicDetail(file: PanFile) { window.open(`/f/${encodeURIComponent(file.fileId)}`, '_blank', 'noopener,noreferrer') }
async function quickReview(file: PanFile, action: 'approve' | 'block') {
  if (busyId.value) return
  busyId.value = file.fileId
  try {
    await reviewFile(file.fileId, action, '', false, file.securityStatus)
    ElMessage.success(action === 'approve' ? '文件已通过' : '文件已封禁')
    detailVisible.value = false
    await refresh()
  } catch (failure) { ElMessage.error(errorMessage(failure)) }
  finally { busyId.value = '' }
}
async function confirmBlock(file: PanFile) {
  try { await ElMessageBox.confirm(`确认封禁“${file.name}”？`, '封禁文件', { confirmButtonText: '确认封禁', cancelButtonText: '取消', type: 'warning' }) } catch { return }
  await quickReview(file, 'block')
}
function reviewFromPreview(file: PanFile, action: 'approve' | 'block' | 'manual_review' | 'rescan') {
  if (action === 'rescan') { detailVisible.value = false; void rescan(file); return }
  if (action === 'block') { void confirmBlock(file); return }
  if (action === 'approve') void quickReview(file, 'approve')
}
const batchVisible = ref(false), batchBusy = ref(false), batchAction = ref<'approve' | 'block' | 'manual_review' | 'rescan'>('rescan'), batchReason = ref(''), batchError = ref('')
function openBatchReview() { batchAction.value = 'rescan'; batchReason.value = ''; batchError.value = ''; batchVisible.value = true }
async function submitBatchReview() {
  if (batchBusy.value || !selectedIds.value.length) return
  batchBusy.value = true; batchError.value = ''
  const targets = selectedIds.value.slice(0, 200)
  try {
    const result = await reviewFilesBatch(targets, batchAction.value, batchReason.value.trim())
    const succeeded = new Set(result.succeeded.map(item => item.fileId)), failures = result.failed.map(item => `${item.fileId}: ${item.message}`)
    selectedIds.value = selectedIds.value.filter(id => !succeeded.has(id))
    if (failures.length) { batchError.value = `成功 ${succeeded.size} 项，失败 ${failures.length} 项：${failures.slice(0, 3).join('；')}`; ElMessage.warning('批量审核部分完成') }
    else { batchVisible.value = false; ElMessage.success(`已处理 ${succeeded.size} 个文件`) }
    await refresh()
  } catch (failure) { batchError.value = errorMessage(failure) } finally { batchBusy.value = false }
}
let downloadController: AbortController | undefined
async function rescan(file: PanFile) {
  if (busyId.value) return
  try { await ElMessageBox.confirm(`重新检测“${file.name}”会加入队列；已有人工结论继续生效，其他文件在取得新结论前暂停访问。`, '重新检测', { confirmButtonText: '重新检测', cancelButtonText: '取消', type: 'warning' }) } catch { return }
  busyId.value = file.fileId
  try { await reviewFile(file.fileId, 'rescan', '管理员发起重新检测'); ElMessage.success('已加入检测队列'); await refresh() } catch (failure) { ElMessage.error(errorMessage(failure)) } finally { busyId.value = '' }
}
async function reviewDownload(file: Pick<PanFile, 'fileId' | 'name'>) {
  if (downloading.value) return
  try { await ElMessageBox.confirm(`下载“${file.name}”用于人工审查。文件可能尚未通过检测，请勿直接执行其中的程序。`, '管理员审查下载', { confirmButtonText: '下载审查副本', cancelButtonText: '取消', type: 'warning' }) } catch { return }
  downloading.value = file.fileId; downloadController = new AbortController()
  try { await downloadReview(file, downloadController.signal); ElMessage.success('审查副本已下载') } catch (failure) { if (!downloadController.signal.aborted) ElMessage.error(errorMessage(failure)) } finally { downloading.value = '' }
}
const evidenceVisible = ref(false), evidenceLoading = ref(false), evidenceName = ref(''), evidenceError = ref(''), evidenceRows = ref<Scan[]>([])
let evidenceRevision = 0
async function openEvidence(fileId: string, name: string) {
  const current = ++evidenceRevision; evidenceName.value = name; evidenceVisible.value = true; evidenceLoading.value = true; evidenceError.value = ''; evidenceRows.value = []
  try { const result = await getScans({ fileId, pageSize: 100 }); if (current === evidenceRevision) evidenceRows.value = result.rows } catch (failure) { if (current === evidenceRevision) evidenceError.value = errorMessage(failure) } finally { if (current === evidenceRevision) evidenceLoading.value = false }
}
function showScan(scan: Scan) { ++evidenceRevision; evidenceName.value = `文件 ${scan.fileId}`; evidenceError.value = ''; evidenceLoading.value = false; evidenceRows.value = [scan]; evidenceVisible.value = true }
function prettyEvidence(value: string) { try { return JSON.stringify(JSON.parse(value), null, 2) } catch { return value || '没有附加证据' } }
const evidenceKind = (kind: string) => ({ manual: '人工决定', provider: '模型结论', provider_failure: '模型失败', rule: '规则命中', error: '检测异常', evidence: '本地证据' }[kind] || '检测证据')

const config = ref<ModerationConfig | null>(null), ai = ref<AiConfig>({ enabled: false, providers: [] }), savingConfig = ref(false), configError = ref('')
const fallback = computed(() => ai.value.fallback && typeof ai.value.fallback === 'object' ? ai.value.fallback as AiProvider : null)
const enabledProviders = computed(() => ai.value.providers.filter(provider => provider.enabled && provider.code))
const testingProvider = ref('')
function addProvider() { ai.value.providers.push({ code: `provider_${Date.now()}`, endpoint: '', model: '', apiKey: '', enabled: false, webSearch: false, transcriptionEnabled: false, transcriptionEndpoint: '', transcriptionModel: '', weight: 1, timeoutSeconds: 30, verifySsl: true }) }
async function saveConfig() {
  if (savingConfig.value || !canSaveAi.value || !config.value || loading.value) return
  if (ai.value.providers.some(provider => provider.enabled && (!provider.code.trim() || !provider.endpoint.trim() || !provider.model.trim() || !provider.apiKey.trim()))) { configError.value = '请补全已启用接口的编号、地址、模型和密钥'; return }
  if (ai.value.providers.some(provider => provider.transcriptionEnabled && (!provider.code?.trim() || !provider.transcriptionEndpoint?.trim() || !provider.transcriptionModel?.trim() || !provider.apiKey?.trim()))) { configError.value = '请补全已启用音频转写接口的编号、HTTPS 地址、转写模型和密钥'; return }
  if (new Set(ai.value.providers.map(provider => provider.code)).size !== ai.value.providers.length) { configError.value = '接口编号不能重复'; return }
  savingConfig.value = true; configError.value = ''
  try { await saveAiConfig(ai.value); ElMessage.success('模型设置已保存'); await load() } catch (failure) { configError.value = errorMessage(failure) } finally { savingConfig.value = false }
}
async function runProviderTest(mode: 'single' | 'chain', providerCode?: string) {
  if (testingProvider.value || !canSaveAi.value) return
  testingProvider.value = mode === 'chain' ? 'chain' : providerCode || 'single'; configError.value = ''
  try { const result = await testModerationProviders(mode, providerCode); const passed = result.attempts.find(item => item.status === 'success'); if (passed) ElMessage.success(`接口 ${passed.providerCode} 测试通过`); else ElMessage.warning('测试未取得有效结构化结论'); if (config.value) config.value = await getModerationConfig() }
  catch (failure) { configError.value = errorMessage(failure) }
  finally { testingProvider.value = '' }
}
const ruleVisible = ref(false), ruleBusy = ref(false), ruleError = ref(''), ruleId = ref<number>(), deletingRule = ref<number>()
const blankRule = (): RuleInput => ({ code: '', title: '', matchType: 'extension', matchValue: '', action: 'blocked', enabled: true })
const ruleForm = ref<RuleInput>(blankRule())
function openRule(rule?: ModerationRule) { ruleId.value = rule?.ruleId; ruleForm.value = rule ? { code: rule.code, title: rule.title, matchType: rule.matchType, matchValue: rule.matchValue, action: 'blocked', enabled: !!rule.enabled } : blankRule(); ruleError.value = ''; ruleVisible.value = true }
async function submitRule() {
  if (ruleBusy.value) return
  if (!/^[a-zA-Z0-9_]{1,64}$/.test(ruleForm.value.code) || !ruleForm.value.title.trim() || !ruleForm.value.matchValue.trim()) { ruleError.value = '请填写有效编号、规则名称和匹配内容'; return }
  ruleBusy.value = true; ruleError.value = ''
  try { await saveModerationRule(ruleId.value, ruleForm.value); ElMessage.success('规则已保存'); ruleVisible.value = false; rules.value = (await getModerationRules()).rows } catch (failure) { ruleError.value = errorMessage(failure) } finally { ruleBusy.value = false }
}
async function removeRule(rule: ModerationRule) {
  if (deletingRule.value) return
  try { await ElMessageBox.confirm(`删除“${rule.title}”后，新检测将不再使用此规则。`, '删除审核规则', { confirmButtonText: '删除', cancelButtonText: '取消', type: 'warning' }) } catch { return }
  deletingRule.value = rule.ruleId
  try { await deleteModerationRule(rule.ruleId); rules.value = (await getModerationRules()).rows; ElMessage.success('规则已删除') } catch (failure) { ElMessage.error(errorMessage(failure)) } finally { deletingRule.value = undefined }
}
onMounted(refresh)
onBeforeUnmount(() => { ++revision; ++evidenceRevision; downloadController?.abort() })
</script>

<style scoped lang="scss">
.card-title { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
.card-title strong, .dialog-filename { overflow-wrap: anywhere; line-height: 1.5; }
.card-title > .el-tag { flex-shrink: 0; }
.secondary { color: var(--wy-muted); font-size: 13px; line-height: 1.7; }
.notice { margin-bottom: 16px; }
.dialog-filename { margin-top: 0; font-size: 15px; }

/* 筛选 */
.filter-dot { width: 6px; height: 6px; margin-left: 6px; border-radius: 50%; background: var(--el-color-primary); }
.more-filters { display: flex; flex-wrap: wrap; align-items: flex-end; gap: 10px 14px; margin: 0 0 12px; padding: 12px 14px 14px; border-radius: 12px; background: var(--wy-soft); }
.more-filters > :is(label, div) { display: grid; gap: 4px; min-width: 0; }
.more-filters > :is(label, div) > span { color: var(--wy-muted); font-size: 12.5px; }
.more-filters .el-select { width: 160px; }
.date-filter :deep(.el-date-editor) { width: 260px; }
.more-filters > .el-button { margin-left: auto; }
.risk-range { display: flex; align-items: center; gap: 6px; }
.risk-range i { color: var(--wy-muted); font-style: normal; }
.risk-range :deep(.el-input-number) { width: 100px; }

/* 列表 */
.pick-row { display: flex; align-items: center; justify-content: space-between; gap: 12px; height: 40px; padding: 0 12px; border-radius: 10px; background: var(--wy-soft); }
.pick-row > div { display: flex; align-items: center; gap: 10px; }
.pick-row .el-button { margin: 0; }
.pick-row :deep(.el-checkbox__label) { color: var(--wy-muted); font-size: 13px; }
.pick-row.is-picked :deep(.el-checkbox__label) { color: var(--wy-text); font-weight: 600; }
.file-row > .el-checkbox { margin: 0 0 0 12px; }
.file-row > .el-tag { min-width: 0; }
.file-row .row-side { justify-content: flex-end; width: 236px; }
.file-summary { display: -webkit-box !important; overflow: hidden; color: var(--wy-regular) !important; -webkit-box-orient: vertical; -webkit-line-clamp: 1; }
.appeal-security { margin-top: 8px; }
.appeal-security :deep(.security-description) { display: -webkit-box; overflow: hidden; -webkit-box-orient: vertical; -webkit-line-clamp: 2; }

/* 规则与配置 */
.config-content { display: grid; gap: var(--wy-gap); }
.config-content > .el-card { min-width: 0; }
.config-content :deep(.el-form-item__content) { min-width: 0; }
.form-grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 0 16px; }
.provider-card { margin-bottom: 14px; padding: 16px 18px 4px; border: 1px solid var(--wy-line); border-radius: var(--wy-r-md); }
.provider-card > .card-title { margin-bottom: 14px; }
.provider-tests { margin-top: 20px; padding-top: 18px; border-top: 1px solid var(--wy-line); }
.provider-tests .card-title p { margin: 2px 0 0; }
.provider-test-actions { display: flex; flex-wrap: wrap; gap: 8px; margin: 12px 0; }
.provider-test-actions .el-button { margin: 0; }
.test-row { display: flex; align-items: flex-start; gap: 12px; padding: 12px 0; border-top: 1px solid var(--wy-line); }
.record-main { flex: 1; min-width: 0; }
.record-main strong { overflow-wrap: anywhere; }
.record-main p { margin: 2px 0 0; }
.scan-reason { font-size: 14px; line-height: 1.7; white-space: pre-wrap; overflow-wrap: anywhere; }
.identifier { margin: 6px 0 0; color: var(--wy-muted); font: 12px/1.5 monospace; overflow-wrap: anywhere; }

/* 证据弹窗 */
.record { padding: 14px 0; border-top: 1px solid var(--wy-line); }
.record:first-child { border-top: 0; }
.evidence-list { min-height: 120px; }
.review-note, .security-scope { font-size: 13px; line-height: 1.7; overflow-wrap: anywhere; }
.review-note { padding: 10px 14px; border-radius: 10px; background: var(--wy-soft); white-space: pre-wrap; }
.security-scope { color: var(--wy-muted); }
.evidence-list details { font-size: 13px; }
.evidence-list summary { color: var(--wy-accent-ink); line-height: 1.7; cursor: pointer; }
.evidence-list pre { max-height: 420px; padding: 12px; overflow: auto; border-radius: 10px; background: var(--wy-soft); font-size: 12px; line-height: 1.6; white-space: pre-wrap; overflow-wrap: anywhere; }
.timeline { margin: 14px 0; padding: 0; list-style: none; }
.timeline li { position: relative; margin-left: 6px; padding: 0 0 14px 20px; border-left: 1px solid var(--wy-border); }
.timeline li::before { content: ''; position: absolute; top: 6px; left: -4px; width: 7px; height: 7px; border-radius: 50%; background: var(--wy-muted); }
.timeline span { color: var(--wy-muted); font-size: 12px; }
.timeline p { margin: 2px 0 0; line-height: 1.6; overflow-wrap: anywhere; }
.record-footer { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 8px 12px; }

@media (max-width: 1180px) {
  .file-row { flex-wrap: wrap; }
  .file-row > .row-main { flex: 1 1 240px !important; }
  .file-row .row-side { flex: 1 1 100% !important; }
}
@media (max-width: 700px) {
  .more-filters > :is(label, div), .more-filters .el-select { width: 100%; }
  .risk-range :deep(.el-input-number) { flex: 1; width: auto; }
  .date-filter :deep(.el-date-editor) { width: 100%; box-sizing: border-box; }
  .more-filters > .el-button { width: 100%; margin: 0; }
  .list-tools > .el-select { flex: 1 1 calc(50% - 4px); width: auto; }
  .list-tools > .tools-search { flex-basis: 100%; }
  .file-row { align-items: flex-start; gap: 10px; }
  .file-row > .el-checkbox { height: 42px; margin: 0; }
  .file-row > .row-main { flex: 1 1 calc(100% - 90px) !important; }
  .file-row > .el-tag { margin: 1px 0 0 78px; }
  .file-row .row-side { flex: 1 1 100% !important; justify-content: flex-start; padding-left: 78px; gap: 4px 16px !important; }
  .file-row .row-side > :last-child { margin-left: auto; }
  .file-summary { -webkit-line-clamp: 2; }
  .form-grid { grid-template-columns: minmax(0, 1fr); }
  .provider-card { padding: 14px 14px 2px; }
  .card-title { align-items: flex-start; }
}
@media (max-width: 380px) {
  .file-row > .el-tag { margin-left: 26px; }
  .file-row .row-side { padding-left: 26px; gap: 4px 12px !important; }
}
</style>
