<template>
  <div class="app-container appeals-page">
    <header class="page-heading"><div><h1>我的申诉</h1><p>文件被封禁或需要人工审核时，可以说明用途并申请复核。</p></div><el-button type="primary" @click="openCreate"><WyIcon :d="iPlus" /><span>提交申诉</span></el-button></header>
    <el-alert v-if="error" :title="error" type="error" :closable="false" show-icon />
    <section class="list-card">
      <div class="list-tools">
        <div class="wy-seg" role="group" aria-label="处理状态"><button v-for="item in statusTabs" :key="item.value" type="button" :class="{ 'is-active': status === item.value }" :aria-pressed="status === item.value" @click="pickStatus(item.value)">{{ item.label }}</button></div>
        <span class="tools-note">共 {{ total }} 条申诉</span>
        <div class="tools-end"><button class="icon-btn" type="button" aria-label="刷新" title="刷新" :disabled="loading" @click="load"><WyIcon :d="iRefresh" /></button></div>
      </div>
      <div v-loading="loading" class="row-list">
        <el-empty v-if="!rows.length" :description="error ? '加载失败，请刷新重试' : status ? '没有符合条件的申诉' : '还没有提交申诉'" :image-size="72" />
        <article v-for="row in rows" :key="row.appealId" class="row-item is-top">
          <FileTile :name="row.name || ''" :size="42" />
          <div class="row-main">
            <div class="row-title"><strong :title="row.name || ''">{{ row.name || '文件已删除' }}</strong><el-tag size="small" :type="appealStatus(row.status).type">{{ appealStatus(row.status).label }}</el-tag></div>
            <p>申诉 #{{ row.appealId }} · {{ displayTime(row.createdAt) }}</p>
            <p class="row-text">{{ row.reason }}</p>
            <div v-if="row.status !== 'pending'" class="review-result"><b>复核结果</b><p>{{ row.reviewNote || '暂无补充说明' }}</p><small v-if="row.reviewedAt">{{ displayTime(row.reviewedAt) }}</small></div>
            <p v-else class="wait-note">已收到申请，复核完成后会在这里显示结果。</p>
          </div>
        </article>
      </div>
      <div v-if="total > 5" class="pagination"><el-select v-model="pageSize" aria-label="每页数量" @change="search"><el-option v-for="size in [5,10,20,50]" :key="size" :value="size" :label="`${size} 条/页`" /></el-select><el-pagination v-model:current-page="page" hide-on-single-page :page-size="pageSize" :total="total" :pager-count="5" layout="prev, pager, next" @current-change="load" /></div>
    </section>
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
import { Search } from '@element-plus/icons-vue'
import FileTile from '@/components/FileTile.vue'
import WyIcon from '@/components/WyIcon.vue'
import { iPlus, iRefresh } from '@/icons/line'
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
const statusTabs = [{ label: '全部', value: '' }, { label: '等待复核', value: 'pending' }, { label: '申诉通过', value: 'approved' }, { label: '申诉驳回', value: 'rejected' }]
function pickStatus(value: string) { if (status.value === value) return; status.value = value; search() }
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
.page-heading { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
.page-heading > .el-button { flex: 0 0 auto; }
.review-result { display: grid; grid-template-columns: auto minmax(0, 1fr) auto; gap: 2px 12px; margin-top: 10px; padding: 10px 14px; border-radius: 12px; background: var(--wy-soft); font-size: 13px; line-height: 21px; }
.review-result b { font-weight: 600; }
.review-result p { margin: 0; color: var(--wy-regular); white-space: pre-wrap; overflow-wrap: anywhere; }
.review-result small { color: var(--wy-muted); font-size: 12px; }
.wait-note { margin-top: 8px !important; }
.el-dialog .notice { margin-bottom: 18px; }
.candidate-search { display: flex; gap: 10px; width: 100%; }
.candidate-search .el-input { flex: 1; min-width: 0; }
.candidate-search .el-button { margin: 0; }
.secondary { color: var(--wy-muted); font-size: 13px; line-height: 1.6; }
@media (max-width: 700px) { .review-result { grid-template-columns: minmax(0, 1fr); } .tools-note { display: none; } .list-tools { flex-wrap: nowrap !important; } .list-tools > .wy-seg { flex: 1; order: 0 !important; width: auto !important; min-width: 0; } .list-tools > .wy-seg > button { padding: 0 9px; } }
</style>
