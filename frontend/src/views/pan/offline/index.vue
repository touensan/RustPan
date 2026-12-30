<template>
  <div class="app-container offline-page">
    <header><div><h1>离线下载</h1><p>添加公网文件地址，完成后自动保存到我的文件并进入安全审核。</p></div><div class="actions"><el-button :icon="Refresh" :loading="loading" @click="load">刷新</el-button><el-button v-hasPermi="['pan:offline:create']" type="primary" :icon="Plus" @click="dialog?.open()">添加任务</el-button></div></header>
    <el-alert v-if="error" :title="error" type="error" show-icon :closable="false" />
    <section v-loading="loading" class="offline-tasks">
      <el-empty v-if="!rows.length" :description="error ? '加载失败，请重试' : '还没有离线任务'" />
      <article v-for="task in rows" :key="task.taskId" class="task-card">
        <div class="task-heading"><strong>{{ task.fileName }}</strong><el-tag :type="status(task.status).type">{{ status(task.status).label }}</el-tag></div>
        <p class="secondary">{{ task.sourceHost }} · {{ task.createdAt }}</p>
        <el-progress v-if="['queued', 'processing'].includes(task.status)" :percentage="percent(task)" :indeterminate="task.status === 'queued'" :duration="3" />
        <p class="size">{{ bytes(task.receivedBytes) }}<span v-if="task.expectedBytes"> / {{ bytes(task.expectedBytes) }}</span><span class="secondary"> · 尝试 {{ task.attempts }} 次</span></p>
        <el-alert v-if="task.lastError" :title="task.lastError" type="warning" :closable="false" />
        <div class="actions task-actions">
          <el-button v-if="task.status === 'completed'" type="primary" plain @click="router.push('/pan/files')">查看我的文件</el-button>
          <el-button v-if="['queued', 'processing'].includes(task.status)" v-hasPermi="['pan:offline:edit']" :loading="busy === task.taskId" @click="act(task, 'cancel')">取消任务</el-button>
          <el-button v-if="task.status === 'failed'" v-hasPermi="['pan:offline:edit']" :loading="busy === task.taskId" type="primary" @click="act(task, 'retry')">重新尝试</el-button>
          <el-button v-if="['failed', 'canceled', 'completed'].includes(task.status)" v-hasPermi="['pan:offline:edit']" :loading="busy === task.taskId" @click="act(task, 'delete')">删除记录</el-button>
        </div>
      </article>
    </section>
    <el-pagination hide-on-single-page v-model:current-page="page" :page-size="10" :total="total" :pager-count="5" layout="prev, pager, next" @current-change="load" />
    <OfflineDialog ref="dialog" @created="refreshTasks" />
  </div>
</template>
<script setup lang="ts">
import OfflineDialog from './OfflineDialog.vue'
import { onMounted, onBeforeUnmount, ref } from 'vue'
import { useRouter } from 'vue-router'
import { Plus, Refresh } from '@element-plus/icons-vue'
import { ElMessage, ElMessageBox } from 'element-plus'
import { automationRequest, bytes, messageOf } from '@/api/pan-automation'
const router = useRouter(), rows = ref<any[]>([]), total = ref(0), page = ref(1), loading = ref(false), error = ref(''), busy = ref('')
let timer: ReturnType<typeof setTimeout> | undefined, disposed = false, revision = 0
const status = (value: string): { label: string; type: 'primary' | 'warning' | 'success' | 'danger' | 'info' } => ({ queued: { label: '等待处理', type: 'info' }, processing: { label: '正在保存', type: 'primary' }, completed: { label: '已保存', type: 'success' }, failed: { label: '保存失败', type: 'danger' }, canceled: { label: '已取消', type: 'info' } }[value] as any || { label: value, type: 'info' })
const percent = (task: any) => task.expectedBytes ? Math.min(99, Math.floor(task.receivedBytes * 100 / task.expectedBytes)) : 0
async function load() {
  if (timer) clearTimeout(timer)
  const current = ++revision; loading.value = true; error.value = ''
  try { const result = await automationRequest('GET', '/pan/offline', undefined, { pageNum: page.value, pageSize: 10 }); if (!disposed && revision === current) { rows.value = result.rows; total.value = Number(result.total) } }
  catch (failure) { if (!disposed && revision === current) error.value = messageOf(failure) }
  finally { if (revision === current) loading.value = false; if (!disposed && rows.value.some(task => ['queued', 'processing'].includes(task.status))) timer = setTimeout(load, 5000) }
}
const dialog = ref<InstanceType<typeof OfflineDialog>>()
function refreshTasks() { page.value = 1; load() }
async function act(task: any, action: string) {
  if (busy.value) return
  if (action === 'delete') { try { await ElMessageBox.confirm('删除这条任务记录？已保存的文件可以继续在我的文件中管理。', '删除记录', { type: 'warning' }) } catch { return } }
  busy.value = task.taskId
  try { const result = await automationRequest('POST', '/pan/offline/action', { taskId: task.taskId, action }); ElMessage.success(result.data?.message || '操作成功'); await load() }
  catch (failure) { ElMessage.error(messageOf(failure)) } finally { busy.value = '' }
}
onMounted(load); onBeforeUnmount(() => { disposed = true; revision++; if (timer) clearTimeout(timer) })
</script>
<style scoped lang="scss">
.offline-page { min-width: 0; color: var(--el-text-color-primary); }
header, .actions, .task-heading { display: flex; align-items: center; gap: 10px; }
header { justify-content: space-between; flex-wrap: wrap; margin-bottom: 20px; }
h1 { font-size: 24px; margin: 0 0 8px; }
p { margin: 0; }
header p, .secondary { color: var(--el-text-color-secondary); font-size: 13px; line-height: 1.6; }
.actions { flex-wrap: wrap; }
.actions .el-button { margin: 0; }
.offline-tasks { display: grid; gap: 12px; grid-template-columns: minmax(0, 1fr); }
.task-card {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  gap: 6px 20px;
  padding: 16px 20px;
  background: var(--el-bg-color);
  border: 1px solid var(--el-border-color-lighter);
  border-radius: 8px;
  overflow-wrap: anywhere;
}
.task-card > * { grid-column: 1; }
.task-heading strong { font-size: 15px; }
.task-heading .el-tag { flex-shrink: 0; }
.size { font-size: 14px; }
.task-card .task-actions { grid-column: 2; grid-row: 1 / span 3; align-self: center; }
.task-card .el-alert { grid-column: 1 / -1; }
.offline-page > .el-alert { margin-bottom: 16px; }
.el-pagination { justify-content: flex-end; margin-top: 16px; }
@media (max-width: 960px) {
  .task-card { grid-template-columns: minmax(0, 1fr); padding: 14px; }
  .task-card .task-actions { grid-area: auto; margin-top: 6px; }
  .task-actions:empty { display: none; }
  .task-heading { justify-content: space-between; }
  .el-pagination { justify-content: center; }
}
@media (max-width: 600px) {
  .offline-page { padding: 16px; }
  h1 { font-size: 22px; }
  header > .actions { width: 100%; }
  header > .actions .el-button { flex: 1; }
}
</style>
