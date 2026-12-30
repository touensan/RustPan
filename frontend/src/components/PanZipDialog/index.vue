<template>
  <el-dialog :model-value="modelValue" title="打包下载" width="min(520px, calc(100vw - 32px))" :close-on-click-modal="false" @update:model-value="value => emit('update:modelValue', value)">
    <div class="zip-dialog">
      <el-alert v-if="error" :title="error" type="warning" :closable="false" show-icon />
      <template v-if="job"><div class="zip-status"><el-tag :type="status.type">{{ status.label }}</el-tag><span v-if="job.fileCount">{{ job.fileCount }} 个文件 · {{ formatFileSize(job.totalBytes) }}</span></div><el-progress v-if="active || job.status === 'completed'" :percentage="progress" :indeterminate="job.status === 'queued'" :status="job.status === 'completed' ? 'success' : undefined" /><p v-if="job.status === 'queued'">已加入打包队列，请稍候。</p><p v-else-if="job.status === 'processing'">正在整理文件。关闭此窗口后任务继续，可再次打开查看进度。</p><p v-else-if="job.status === 'completed'">压缩包 {{ formatFileSize(job.zipBytes) }} 已生成。下载时会再次确认文件与分享权限。</p><p v-else>{{ job.error || (job.status === 'canceled' ? '打包任务已取消。' : '压缩包已不可用，可以重新创建任务。') }}</p><p class="secondary">有效期至 {{ dateText(job.expiresAt) }}；文件删除、封禁或分享撤销后，压缩包也将停止访问。</p></template>
      <p v-else>正在提交 {{ fileIds.length }} 个文件的打包任务…</p>
      <p class="secondary">每次最多 50 个文件，原始总量不超过 1 GiB。压缩包默认保留 24 小时。</p>
    </div>
    <template #footer><el-button @click="emit('update:modelValue', false)">关闭</el-button><el-button v-if="active && canCreate" :loading="busy" @click="cancel">取消打包</el-button><el-button v-if="error && active && canList" :loading="busy" @click="poll">重试查询</el-button><el-button v-if="(!job || ['failed', 'canceled', 'expired'].includes(job.status)) && canCreate" :loading="busy" @click="start">重新打包</el-button><el-button v-if="job?.status === 'completed' && canDownload" type="primary" :loading="busy" @click="download">下载压缩包</el-button></template>
  </el-dialog>
</template>
<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { ElMessage } from 'element-plus'
import { cancelZip, createZip, getZip, streamDownload, type ZipJob } from '@/api/pan-shares'
import { formatFileSize } from '@/api/pan'
import { formatPanTime } from '@/utils/pan-time'
const props = withDefaults(defineProps<{ modelValue: boolean; fileIds: string[]; shareCode?: string; canCreate?: boolean; canList?: boolean; canDownload?: boolean }>(), { canCreate: true, canList: true, canDownload: true })
const emit = defineEmits<{ 'update:modelValue': [value: boolean] }>()
const job = ref<ZipJob>(), error = ref(''), busy = ref(false)
const active = computed(() => !!job.value && ['queued', 'processing'].includes(job.value.status))
const progress = computed(() => job.value?.status === 'completed' ? 100 : Math.min(99, Math.max(0, Math.round(Number(job.value?.progress || 0)))))
const status = computed(() => ({ queued: { label: '等待打包', type: 'info' }, processing: { label: '正在打包', type: 'warning' }, completed: { label: '打包完成', type: 'success' }, failed: { label: '打包失败', type: 'danger' }, canceled: { label: '已取消', type: 'info' }, expired: { label: '已过期', type: 'info' } } as const)[job.value?.status || 'queued'])
const dateText = (value: string) => formatPanTime(value)
const message = (cause: unknown) => cause instanceof Error ? cause.message : '操作失败，请重试'
let timer: ReturnType<typeof setTimeout> | undefined, revision = 0, selectionKey = ''
function stop() { clearTimeout(timer); timer = undefined }
async function start() {
  if (busy.value || !props.canCreate) return
  if (!props.fileIds.length || props.fileIds.length > 50) { error.value = '请选择 1 至 50 个文件'; return }
  const current = ++revision; stop(); busy.value = true; error.value = ''; job.value = undefined
  try { const result = await createZip([...props.fileIds], props.shareCode); if (current === revision) { job.value = result; schedule() } } catch (cause) { if (current === revision) error.value = message(cause) } finally { if (current === revision) busy.value = false }
}
function schedule() { stop(); if (props.modelValue && active.value && props.canList) timer = setTimeout(poll, 2000) }
async function poll() {
  if (!job.value || !props.canList) return
  const current = revision; stop()
  try { const result = await getZip(job.value.jobId, !!props.shareCode); if (current === revision) { job.value = result; error.value = ''; schedule() } } catch (cause) { if (current === revision) error.value = message(cause) }
}
async function cancel() { if (!job.value || busy.value || !props.canCreate) return; busy.value = true; stop(); try { await cancelZip(job.value.jobId, !!props.shareCode); await poll() } catch (cause) { error.value = message(cause) } finally { busy.value = false } }
async function download() { if (!job.value || busy.value || !props.canDownload) return; busy.value = true; error.value = ''; try { await streamDownload(`/api/pan/zip/${encodeURIComponent(job.value.jobId)}/download`, '分享文件.zip'); ElMessage.success('下载已开始') } catch (cause) { error.value = message(cause) } finally { busy.value = false } }
watch(() => props.modelValue, value => { if (!value) { stop(); return } const key = `${props.shareCode || ''}:${props.fileIds.join(',')}`; if (key !== selectionKey || !job.value) { selectionKey = key; void start() } else void poll() })
onBeforeUnmount(() => { ++revision; stop() })
</script>
<style scoped>.zip-dialog{display:grid;gap:16px;min-width:0}.zip-dialog p{margin:0;line-height:1.7;overflow-wrap:anywhere}.zip-status{display:flex;align-items:center;flex-wrap:wrap;gap:10px}.secondary{color:var(--el-text-color-secondary);font-size:13px}</style>
