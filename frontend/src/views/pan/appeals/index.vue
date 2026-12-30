<template>
  <div class="app-container appeals-page">
    <header class="page-heading"><div><h1>我的申诉</h1><p>文件被封禁或需要人工审核时，可以说明用途并申请复核。</p></div><div class="heading-actions"><el-button :icon="Refresh" :loading="loading" @click="load">刷新</el-button><el-button type="primary" :icon="Plus" @click="openCreate">提交申诉</el-button></div></header>
    <el-alert v-if="error" class="notice" :title="error" type="error" :closable="false" show-icon />
    <el-form inline class="filters" @submit.prevent="search"><el-form-item label="处理状态"><el-select v-model="status" clearable placeholder="全部状态" @change="search"><el-option label="等待复核" value="pending" /><el-option label="申诉通过" value="approved" /><el-option label="申诉驳回" value="rejected" /></el-select></el-form-item><el-form-item><span class="secondary">共 {{ total }} 条申诉</span></el-form-item></el-form>
    <div v-loading="loading" class="appeal-list">
      <el-empty v-if="!rows.length" :description="error ? '加载失败，请刷新重试' : status ? '没有符合条件的申诉' : '还没有提交申诉'" />
      <article v-for="row in rows" :key="row.appealId" class="appeal-card">
        <div class="card-title"><strong>{{ row.name || '文件已删除' }}</strong><el-tag :type="appealStatus(row.status).type">{{ appealStatus(row.status).label }}</el-tag></div>
        <p class="secondary">申诉 #{{ row.appealId }} · {{ displayTime(row.createdAt) }}</p>
        <dl><dt>申诉说明</dt><dd>{{ row.reason }}</dd><template v-if="row.status !== 'pending'"><dt>复核结果</dt><dd>{{ row.reviewNote || '暂无补充说明' }}</dd></template></dl>
        <p v-if="row.reviewedAt" class="secondary">处理时间 {{ displayTime(row.reviewedAt) }}</p><p v-else class="secondary">已收到申请，复核完成后会在这里显示结果。</p>
      </article>
    </div>
    <div class="pagination"><el-select v-model="pageSize" aria-label="每页数量" @change="search"><el-option v-for="size in [5,10,20,50]" :key="size" :value="size" :label="`${size} 条/页`" /></el-select><el-pagination v-model:current-page="page" :page-size="pageSize" :total="total" :pager-count="5" layout="prev, pager, next" @current-change="load" /></div>
    <el-dialog v-model="createVisible" title="申请文件复核" width="min(560px, calc(100vw - 32px))" :close-on-click-modal="!submitting" :close-on-press-escape="!submitting" :show-close="!submitting">
      <el-alert class="notice" title="请说明文件内容、用途和误判原因。同一文件每天可申诉一次，等待复核时不能重复提交。" type="info" :closable="false" show-icon />
      <el-alert v-if="formError" class="notice" :title="formError" type="error" :closable="false" show-icon />
      <el-form label-position="top" @submit.prevent="submit">
        <el-form-item label="文件状态"><el-radio-group v-model="candidateStatus" @change="loadCandidates"><el-radio-button value="manual_review">待人工审核</el-radio-button><el-radio-button value="blocked">未通过</el-radio-button></el-radio-group></el-form-item>
        <el-form-item label="搜索文件"><div class="candidate-search"><el-input v-model="keyword" placeholder="输入文件名称" clearable maxlength="180" @keyup.enter="loadCandidates" /><el-button :icon="Search" :loading="candidateLoading" @click="loadCandidates">搜索</el-button></div></el-form-item>
        <el-form-item label="选择文件" required><el-select v-model="selectedId" placeholder="选择需要复核的文件" filterable :loading="candidateLoading" style="width:100%"><el-option v-for="file in candidates" :key="file.fileId" :label="file.name" :value="file.fileId" /></el-select><span class="secondary">{{ candidateTotal > 100 ? '匹配文件超过 100 个，请缩小搜索范围。' : !candidateLoading && !candidates.length ? '没有可申诉文件，可切换状态或搜索名称。' : `找到 ${candidateTotal} 个文件` }}</span></el-form-item>
        <el-form-item label="申诉说明" required><el-input v-model="reason" type="textarea" :rows="5" :maxlength="1000" show-word-limit placeholder="请具体说明文件的内容和合法用途，至少 8 个字。" /></el-form-item>
      </el-form>
      <template #footer><el-button :disabled="submitting" @click="createVisible = false">取消</el-button><el-button type="primary" :loading="submitting" :disabled="!selectedId || reason.trim().length < 8" @click="submit">提交申诉</el-button></template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { ElMessage } from 'element-plus'
import { Plus, Refresh, Search } from '@element-plus/icons-vue'
import { getPanFiles, type PanFile } from '@/api/pan'
import { getAppeals, createAppeal, appealStatus, displayTime, errorMessage, type Appeal } from '@/api/pan-moderation'

const rows = ref<Appeal[]>([]), loading = ref(false), error = ref(''), total = ref(0), page = ref(1), pageSize = ref(10), status = ref('')
const createVisible = ref(false), submitting = ref(false), formError = ref(''), candidateLoading = ref(false), candidates = ref<PanFile[]>([])
const candidateStatus = ref('blocked'), keyword = ref(''), selectedId = ref(''), reason = ref(''), candidateTotal = ref(0)
let listRevision = 0, candidateRevision = 0
async function load() {
  const revision = ++listRevision; loading.value = true; error.value = ''
  try { const result = await getAppeals({ pageNum: page.value, pageSize: pageSize.value, status: status.value }); if (revision === listRevision) { rows.value = result.rows; total.value = Number(result.total) } }
  catch (failure) { if (revision === listRevision) { error.value = errorMessage(failure); rows.value = []; total.value = 0 } }
  finally { if (revision === listRevision) loading.value = false }
}
function search() { page.value = 1; void load() }
function openCreate() { selectedId.value = ''; reason.value = ''; keyword.value = ''; formError.value = ''; createVisible.value = true; void loadCandidates() }
async function loadCandidates() {
  const revision = ++candidateRevision; candidateLoading.value = true; selectedId.value = ''; formError.value = ''
  try { const result = await getPanFiles({ pageSize: 100, keyword: keyword.value, status: candidateStatus.value }); if (revision === candidateRevision) { candidates.value = result.rows; candidateTotal.value = Number(result.total) } }
  catch (failure) { if (revision === candidateRevision) { candidates.value = []; candidateTotal.value = 0; formError.value = errorMessage(failure) } }
  finally { if (revision === candidateRevision) candidateLoading.value = false }
}
async function submit() {
  if (submitting.value) return
  if (!selectedId.value || reason.value.trim().length < 8) { formError.value = '请选择文件并填写至少 8 个字的说明'; return }
  submitting.value = true; formError.value = ''
  try { await createAppeal(selectedId.value, reason.value.trim()); ElMessage.success('申诉已提交，等待管理员复核'); createVisible.value = false; status.value = ''; page.value = 1; await load() }
  catch (failure) { formError.value = errorMessage(failure) }
  finally { submitting.value = false }
}
onMounted(load)
</script>

<style scoped lang="scss">
.appeals-page{color:var(--el-text-color-primary);min-width:0}.page-heading,.heading-actions,.card-title,.pagination,.candidate-search{display:flex;align-items:center;gap:12px}.page-heading{justify-content:space-between;flex-wrap:wrap;margin-bottom:24px}.page-heading h1{font-size:24px;margin:0 0 8px}.page-heading p,.secondary{font-size:13px;color:var(--el-text-color-secondary);line-height:1.6}.page-heading p{margin:0}.notice{margin-bottom:18px}.filters :deep(.el-select){width:180px}.appeal-list{min-height:200px}.appeal-card{padding:20px;border:1px solid var(--el-border-color-lighter);border-radius:6px;background:var(--el-bg-color);margin-bottom:16px}.card-title{justify-content:space-between;align-items:flex-start}.card-title strong{overflow-wrap:anywhere;line-height:1.5}.card-title .el-tag{flex-shrink:0}dl{margin:18px 0}dt{font-size:13px;color:var(--el-text-color-secondary);margin:12px 0 6px}dd{margin:0;white-space:pre-wrap;overflow-wrap:anywhere;line-height:1.7;font-size:14px}.pagination{justify-content:flex-end;flex-wrap:wrap;margin-top:20px}.pagination>.el-select{width:110px}.candidate-search{width:100%}.candidate-search .el-input{flex:1;min-width:0}.candidate-search .el-button{margin:0}.heading-actions .el-button+.el-button{margin-left:0}@media(max-width:600px){.appeals-page{padding:16px}.page-heading{gap:16px}.page-heading h1{font-size:22px}.appeal-card{padding:16px}.heading-actions{width:100%}.heading-actions .el-button{flex:1}.pagination{justify-content:center;gap:8px}.pagination :deep(.el-pagination){padding:0;max-width:100%}.card-title{gap:8px}.card-title strong{font-size:14px}}
</style>
