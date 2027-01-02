<template>
  <div class="app-container offline-page">
    <header class="page-heading"><div><h1>离线下载</h1><p>添加公网文件地址，完成后自动保存到我的文件并进入安全审核。</p></div><el-button v-hasPermi="['pan:offline:create']" type="primary" @click="dialog?.open()"><WyIcon :d="iPlus" /><span>添加任务</span></el-button></header>
    <el-alert v-if="error" :title="error" type="error" show-icon :closable="false" />
    <section class="list-card">
      <div class="list-tools"><h2>任务列表</h2><span class="tools-note">共 {{ total }} 个</span><div class="tools-end"><button class="icon-btn" type="button" aria-label="刷新" title="刷新" :disabled="loading" @click="load"><WyIcon :d="iRefresh" /></button></div></div>
      <div v-loading="loading && !rows.length" class="row-list">
        <el-empty v-if="!rows.length" :description="error ? '加载失败，请重试' : '还没有离线任务'" :image-size="72" />
        <article v-for="task in rows" :key="task.taskId" class="row-item is-stack">
          <FileTile :name="task.fileName" :size="42" />
          <div class="row-main">
            <div class="row-title"><strong :title="task.fileName">{{ task.fileName }}</strong><el-tag size="small" :type="status(task.status).type">{{ status(task.status).label }}</el-tag></div>
            <p>{{ bytes(task.receivedBytes) }}<template v-if="task.expectedBytes && task.status !== 'completed'"> / {{ bytes(task.expectedBytes) }}</template><span class="wide-only"> · {{ task.sourceHost }}</span> · {{ String(task.createdAt).slice(0, 16) }}<template v-if="task.attempts > 1"> · 尝试 {{ task.attempts }} 次</template></p>
            <el-progress v-if="['queued', 'processing'].includes(task.status)" :percentage="percent(task)" :indeterminate="task.status === 'queued'" :duration="3" :stroke-width="5" />
            <p v-if="task.lastError" class="task-error">{{ task.lastError }}</p>
          </div>
          <div class="row-side">
            <el-button v-if="task.status === 'completed'" link type="primary" @click="router.push('/pan/files')">查看我的文件</el-button>
            <el-button v-if="['queued', 'processing'].includes(task.status)" v-hasPermi="['pan:offline:edit']" link type="primary" :loading="busy === task.taskId" @click="act(task, 'cancel')">取消任务</el-button>
            <el-button v-if="task.status === 'failed'" v-hasPermi="['pan:offline:edit']" link type="primary" :loading="busy === task.taskId" @click="act(task, 'retry')">重新尝试</el-button>
            <button v-if="['failed', 'canceled', 'completed'].includes(task.status)" v-hasPermi="['pan:offline:edit']" class="icon-btn" type="button" aria-label="删除记录" title="删除记录" :disabled="busy === task.taskId" @click="act(task, 'delete')"><WyIcon :d="iTrash" /></button>
          </div>
        </article>
      </div>
      <div v-if="total > 10" class="pagination"><el-pagination v-model:current-page="page" hide-on-single-page :page-size="10" :total="total" :pager-count="5" layout="prev, pager, next" @current-change="load" /></div>
    </section>
    <OfflineDialog ref="dialog" @created="refreshTasks" />
  </div>
</template>
<script setup lang="ts">
import OfflineDialog from './OfflineDialog.vue'
import { onMounted, onBeforeUnmount, ref } from 'vue'
import { useRouter } from 'vue-router'
import FileTile from '@/components/FileTile.vue'
import WyIcon from '@/components/WyIcon.vue'
import { iPlus, iRefresh, iTrash } from '@/icons/line'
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
.page-heading { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
.page-heading > .el-button { flex: 0 0 auto; }
.row-main .el-progress { max-width: 520px; margin-top: 6px; }
@media (max-width: 700px) { .wide-only { display: none; } .row-side { margin-top: -8px; } }
.task-error { color: var(--wy-danger-ink) !important; }
</style>
