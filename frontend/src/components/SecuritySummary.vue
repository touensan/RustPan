<template>
  <button v-if="summary && quiet && settled" type="button" class="quiet-status" :title="compactText" :aria-label="`${t('查看完整检测描述')}：${compactText}`" @click="detailsVisible = true"><el-tag size="small" :type="displayStatusInfo.type">{{ t(displayStatusInfo.label) }}</el-tag></button>
  <section v-else-if="summary" class="security-summary" :class="{ compact }" aria-label="文件安全摘要">
    <template v-if="compact">
      <el-tag size="small" :type="displayStatusInfo.type">{{ t(displayStatusInfo.label) }}</el-tag>
      <button type="button" class="compact-description" :title="compactText" :aria-label="`${t('查看完整检测描述')}：${compactText}`" @click="detailsVisible = true">
        {{ compactText }}
      </button>
      <el-button v-if="detailsButton" link type="primary" size="small" @click="detailsVisible = true">{{ t('完整描述') }}</el-button>
    </template>
    <template v-else>
      <div class="security-verdict" :class="`verdict-${statusTone}`">
        <span class="verdict-icon"
          ><el-icon><component :is="statusIcon" /></el-icon
        ></span>
        <div>
          <strong>{{ verdictTitle }}</strong>
          <p>{{ verdictSubtitle }}</p>
        </div>
      </div>
      <div class="security-description">
        <strong>{{ t('检测描述') }}</strong>
        <p>{{ displayDescription }}</p>
      </div>
      <dl class="security-facts">
        <div v-if="fileType">
          <dt>{{ t('文件类型') }}</dt>
          <dd>{{ fileType.toUpperCase() }}</dd>
        </div>
        <div>
          <dt>{{ t('风险等级') }}</dt>
          <dd>{{ riskLevel }}</dd>
        </div>
        <div>
          <dt>{{ t('检测结果') }}</dt>
          <dd>{{ resultText }}</dd>
        </div>
        <div v-if="summary.source !== 'legacy' && !summary.historical">
          <dt>{{ t('检测方式') }}</dt>
          <dd>
            {{ sourceLabel(summary.source) }}
          </dd>
        </div>
      </dl>
      <p v-if="queueProgress" class="security-queue">{{ queueProgress }}</p>
      <p v-if="summary.manualDecision && summary.latest && summary.latest.source && summary.latest.source !== 'manual'" class="security-latest">最近自动记录为“{{ statusInfoFor(summary.latest.status).label }}”，当前仍以人工结论为准。</p>
    </template>
  </section>
  <el-dialog v-if="compact" v-model="detailsVisible" :title="t('文件检测详情')" width="min(620px, calc(100vw - 28px))" align-center append-to-body destroy-on-close>
    <SecuritySummary :summary="summary" :file-type="fileType" :queue-ahead="queueAhead" :eta-seconds="etaSeconds" />
  </el-dialog>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue'
import type { SecuritySummary as SecuritySummaryData } from '@/api/pan'
import { isInputAdaptationMessage, moderationDescription, moderationQueueText, securityStatusInfo as statusInfoFor } from '@/utils/security-status'
import { CircleCheckFilled, InfoFilled, WarningFilled } from '@element-plus/icons-vue'
import { t } from '@/portal/i18n'
const props = withDefaults(
  defineProps<{
    summary?: SecuritySummaryData | null
    compact?: boolean
    /** 列表里使用：已通过且没有待处理事项时只显示状态，点开再看描述。 */
    quiet?: boolean
    fileType?: string
    detailsButton?: boolean
    queueAhead?: number | null
    etaSeconds?: number | null
  }>(),
  {
    compact: false,
    quiet: false,
    fileType: '',
    detailsButton: true,
    queueAhead: null,
    etaSeconds: null,
  },
)
const detailsVisible = ref(false)
const statusInfo = computed(() => props.summary?.displayStatus ? { label: props.summary.displayStatus, type: statusInfoFor(props.summary.status).type } : statusInfoFor(props.summary?.status))
const adaptationPending = computed(() => !['normal', 'approved', 'blocked'].includes(props.summary?.status || '') && !props.summary?.failure && (isInputAdaptationMessage(props.summary?.description) || isInputAdaptationMessage(props.summary?.limitations)))
const displayStatusInfo = computed(() => (adaptationPending.value ? { label: '需重新分析', type: 'info' as const } : statusInfo.value))
const displayDescription = computed(() => t(props.summary?.reviewLimited || props.summary?.inspectionRejected ? props.summary.description : moderationDescription(props.summary?.description)))
const validQueueNumber = (value: unknown) => {
  if (value === null || value === undefined || value === '') return null
  const parsed = Number(value)
  return Number.isFinite(parsed) && parsed >= 0 ? parsed : null
}
const queueAhead = computed(() => {
  const queue = props.summary?.queue
  const position = validQueueNumber(queue?.position)
  return validQueueNumber(props.queueAhead) ?? validQueueNumber(queue?.ahead) ?? validQueueNumber(queue?.queueAhead) ?? validQueueNumber(queue?.queue_ahead) ?? (position === null ? null : Math.max(0, position - 1)) ?? validQueueNumber(props.summary?.queueAhead) ?? validQueueNumber(props.summary?.queue_ahead)
})
const etaSeconds = computed(() => {
  const queue = props.summary?.queue
  const estimate = queue?.status === 'processing' ? queue.estimatedCompletionSeconds : queue?.estimatedStartSeconds
  return validQueueNumber(props.etaSeconds) ?? validQueueNumber(estimate) ?? validQueueNumber(queue?.etaSeconds) ?? validQueueNumber(queue?.eta_seconds) ?? validQueueNumber(props.summary?.etaSeconds) ?? validQueueNumber(props.summary?.eta_seconds)
})
const queueProgress = computed(() => props.summary?.queue?.message || moderationQueueText(props.summary?.queue?.status || props.summary?.status, queueAhead.value, etaSeconds.value))
const compactText = computed(() => props.summary?.failure ? displayDescription.value : queueProgress.value || displayDescription.value)
const retentionWarning = computed(() => props.summary?.historicalRetentionWarning === true)
const statusTone = computed(() => (matchesStatus('normal', 'approved') ? 'safe' : props.summary?.status === 'blocked' ? 'danger' : 'pending'))
const settled = computed(() => statusTone.value === 'safe' && !props.summary?.failure && !props.summary?.storageUnavailable && !queueProgress.value)
const statusIcon = computed(() => (statusTone.value === 'safe' ? CircleCheckFilled : statusTone.value === 'danger' ? WarningFilled : InfoFilled))
const verdictTitle = computed(() => t(props.summary?.storageUnavailable ? '文件不可用' : statusTone.value === 'safe' && (props.summary?.asyncModeration || props.summary?.reviewLimited) ? (props.summary.displayStatus || '可用') : retentionWarning.value ? '已通过' : adaptationPending.value ? '自动分析尚未完成' : statusTone.value === 'safe' ? '已通过' : props.summary?.status === 'blocked' ? '未通过' : props.summary?.status === 'manual_review' ? '可能有风险，需进一步确认' : statusInfo.value.label))
const verdictSubtitle = computed(() => (props.summary?.storageUnavailable ? '原文件当前不可读取，与内容审核结论分开记录；不能提供下载。' : props.summary?.asyncModeration && statusTone.value === 'safe' ? '文件可按原有权限访问。后台正在检测，发现明确违规时会限制访问。' : props.summary?.failure ? props.summary.failure.action : retentionWarning.value ? '未发现明确违法或恶意证据；下载和打开前请确认文件来源可靠。' : adaptationPending.value ? '原文件需要压缩、抽样或分段后重新交给 AI，不应因输入大小直接判定风险。' : statusTone.value === 'safe' ? props.summary?.reviewLimited ? '已检查的材料中未发现明确违规，其他部分未作结论。' : `${sourceLabel(props.summary?.source)}暂未发现具体违规内容，允许访问。` : props.summary?.status === 'blocked' ? (props.summary?.inspectionRejected ? '内容未能有效检查，本站拒绝提供；这不代表已确认违法内容。' : '检测发现风险或具体可疑内容，本站拒绝提供。') : props.summary?.status === 'manual_review' ? 'AI 检测到需要进一步核对的线索，当前尚无足够证据判定违规。' : '检测尚未形成可直接放行的结论。'))
const resultText = computed(() => t(props.summary?.asyncModeration && statusTone.value === 'safe' ? '正常可用（异步审核中）' : props.summary?.reviewLimited ? (props.summary.displayStatus || '有限检测') : retentionWarning.value ? '已通过' : adaptationPending.value ? '需重新适配后检测，不是风险结论' : statusTone.value === 'safe' ? '已通过' : props.summary?.status === 'blocked' ? '未通过' : props.summary?.status === 'manual_review' ? '发现可疑线索，尚无明确违规证据' : statusInfo.value.label))
const riskLevel = computed(() => {
  const raw = props.summary?.riskScore
  const value = raw === null || raw === undefined || raw === '' ? Number.NaN : Number(raw)
  const score = Number.isFinite(value) ? value.toFixed(4) : t('未记录')
  const label = retentionWarning.value ? '请注意风险' : adaptationPending.value ? '分析未完成' : statusTone.value === 'safe' ? '暂未发现' : statusTone.value === 'danger' ? (props.summary?.inspectionRejected ? '无法判定' : '高风险') : props.summary?.status === 'manual_review' ? '可能有风险' : '待确认'
  return `${t(label)} / ${score}`
})
function matchesStatus(...statuses: string[]) {
  return statuses.includes(props.summary?.status || '')
}
const sourceLabel = (source?: string) =>
  t(
    (
      {
        system: '检测失败记录',
        policy: '自动访问策略',
        manual: '人工复核',
        ai: 'AI 模型检测',
        local: 'AI 审核前置解析',
        clamav: '恶意程序签名检测',
        rule: 'AI 审核规则',
        legacy: '安全检测',
        queue: 'AI 检测队列',
        state: '当前状态',
      } as Record<string, string>
    )[source || ''] || 'AI 安全检测',
  )
</script>

<style scoped>
.quiet-status { display: inline-flex; padding: 0; border: 0; border-radius: 7px; background: transparent; cursor: pointer; }
.quiet-status .el-tag { cursor: inherit; }
.quiet-status:focus-visible { outline: 2px solid var(--el-color-primary); outline-offset: 2px; }
.security-summary.compact {
  display: flex;
  align-items: center;
  gap: 2px 8px;
  flex-wrap: wrap;
  min-height: 24px;
  width: 100%;
  max-width: 100%;
  overflow: hidden;
}
.compact > .el-tag,
.compact > .el-button {
  flex-shrink: 0;
}
.compact-description {
  order: 3;
  min-width: 0;
  flex: 1 1 100%;
  margin: 0;
  padding: 0;
  border: 0;
  background: transparent;
  text-align: left;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font: inherit;
  font-size: 12px !important;
  font-weight: 400;
  line-height: 1.7;
  color: var(--el-text-color-secondary);
  cursor: pointer;
  -webkit-text-size-adjust: 100%;
  text-size-adjust: 100%;
}
.compact-description:hover,
.compact-description:focus-visible {
  color: var(--el-color-primary);
  text-decoration: underline;
}
.compact-description:focus-visible {
  outline: 2px solid var(--el-color-primary-light-5);
  outline-offset: 2px;
  border-radius: 3px;
}
.security-summary {
  min-width: 0;
}
.security-verdict {
  display: flex;
  align-items: center;
  gap: 13px;
}
.verdict-icon {
  display: grid;
  place-items: center;
  width: 40px;
  height: 40px;
  border-radius: 50%;
  flex: 0 0 auto;
  background: var(--wy-soft);
  font-size: 20px;
}
.security-verdict strong {
  display: block;
  font-size: 15px;
  font-weight: 600;
}
.security-verdict p {
  margin: 2px 0 0;
  font-size: 13px;
  line-height: 1.6;
  color: var(--el-text-color-secondary);
}
.verdict-safe .verdict-icon {
  color: var(--el-color-success);
}
.verdict-danger .verdict-icon {
  color: var(--el-color-danger);
}
.verdict-pending .verdict-icon {
  color: var(--el-color-info);
}
.security-description {
  margin: 16px 0 4px;
  padding: 13px 14px;
  overflow-wrap: anywhere;
  border-radius: var(--wy-r-md);
  background: var(--wy-soft);
}
.security-description > strong {
  display: block;
  margin-bottom: 4px;
  font-size: 13px;
  font-weight: 600;
}
.security-description p {
  margin: 0;
  white-space: pre-wrap;
  color: var(--el-text-color-regular);
  font-size: 13px;
  line-height: 1.7;
}
.security-facts {
  margin: 12px 0 0;
}
.security-facts > div {
  display: flex;
  justify-content: space-between;
  gap: 16px;
  padding: 9px 0;
  border-bottom: 1px solid var(--el-border-color-lighter);
  font-size: 13px;
  line-height: 20px;
}
.security-facts > div:last-child {
  padding-bottom: 0;
  border-bottom: 0;
}
.security-facts dt {
  color: var(--el-text-color-secondary);
}
.security-facts dd {
  margin: 0;
  font-weight: 500;
  text-align: right;
  overflow-wrap: anywhere;
}
.security-queue,
.security-latest {
  margin: 10px 0 0;
  padding: 10px 12px;
  border-radius: 12px;
  background: var(--wy-soft);
  font-size: 13px;
  line-height: 1.75;
  color: var(--el-text-color-secondary);
  overflow-wrap: anywhere;
}
.security-queue {
  color: var(--el-text-color-regular);
}
.compact .security-queue,
.compact .security-latest {
  padding: 7px 9px;
  margin-top: 7px;
}
</style>
