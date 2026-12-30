<template>
  <div class="app-container operations-audit"><header><div><h1>运营审计</h1><p>查看账号维护、授权撤销、只读模拟和报表导出的操作者与原因。</p></div><el-button :icon="Refresh" :loading="loading" @click="load">刷新</el-button></header><el-alert v-if="error" :title="error" type="error" :closable="false" show-icon />
    <div v-if="canExport" class="export-bar"><span>导出页（每页最多 10000 行）</span><el-input-number v-model="exportPage" :min="1" :max="1000000" :precision="0" controls-position="right" aria-label="审计导出页" /><el-button :icon="Download" :loading="exporting" @click="download">导出 CSV</el-button><span v-if="hasMore" class="secondary">还有后续记录，请增加导出页继续。</span></div>
    <section v-loading="loading" class="audit-list"><el-empty v-if="!rows.length" :description="error ? '加载失败，请重试' : '暂无运营审计记录'" /><article v-for="record in rows" :key="record.auditId" class="audit-card"><div class="card-heading"><strong>{{ actionLabel(record.action) }}</strong><span class="secondary">{{ dateText(record.createdAt) }}</span></div><p class="secondary">记录 #{{ record.auditId }} · 操作人 {{ record.actorName || record.actorId }} · {{ targetLabel(record.targetType) }} {{ record.targetId }}</p><p class="reason">{{ record.reason }}</p><details v-if="record.detailsJson"><summary>查看变更摘要</summary><pre>{{ details(record.detailsJson) }}</pre></details></article></section><div class="pagination"><span class="secondary">共 {{ total }} 条记录</span><el-select v-model="pageSize" aria-label="每页审计数量" @change="search"><el-option v-for="size in [10,20,50,100]" :key="size" :value="size" :label="`${size} 条/页`" /></el-select><el-pagination v-model:current-page="page" :page-size="pageSize" :total="total" :pager-count="5" layout="prev, pager, next" @current-change="load" /></div>
  </div>
</template>
<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { Refresh, Download } from '@element-plus/icons-vue'
import { ElMessage } from 'element-plus'
import auth from '@/plugins/auth'
import { exportOperations, getOperationsAudit, type OperationsAudit } from '@/api/pan-operations'
import { formatPanTime } from '@/utils/pan-time'
const rows = ref<OperationsAudit[]>([]), total = ref(0), page = ref(1), pageSize = ref(10), loading = ref(false), error = ref(''), exporting = ref(false), exportPage = ref(1), hasMore = ref(false)
const canExport = computed(() => auth.hasPermiAnd(['pan:manage:export', 'pan:manage:audit:list']))
const actionLabel = (value: string) => ({ 'user.update': '维护用户状态与用户组', 'api.revoke': '撤销用户 API Key', 'support.start': '发起只读模拟查看', 'support.end': '结束只读模拟查看', 'report.export': '导出业务数据' } as Record<string, string>)[value] || value
const targetLabel = (value: string) => ({ user: '用户', files: '文件报表', users: '用户报表', orders: '订单报表', shares: '分享报表', audit: '审计报表' } as Record<string, string>)[value] || value
const dateText = (value: string) => formatPanTime(value)
const details = (value: string) => { try { return JSON.stringify(JSON.parse(value), null, 2) } catch { return value } }
const message = (failure: unknown) => failure instanceof Error ? failure.message : '操作失败，请重试'
let revision = 0
async function load() { const current = ++revision; loading.value = true; error.value = ''; try { const result = await getOperationsAudit(page.value, pageSize.value, ''); if (current === revision) { rows.value = result.rows; total.value = Number(result.total) } } catch (failure) { if (current === revision) error.value = message(failure) } finally { if (current === revision) loading.value = false } }
function search() { page.value = 1; void load() }
async function download() { if (exporting.value) return; exporting.value = true; error.value = ''; try { const result = await exportOperations('audit', exportPage.value); hasMore.value = result.hasMore; ElMessage.success(`第 ${result.page} 页审计下载已开始`); await load() } catch (failure) { error.value = message(failure) } finally { exporting.value = false } }
onMounted(load); onBeforeUnmount(() => { ++revision })
</script>
<style scoped>.operations-audit{min-width:0;color:var(--el-text-color-primary)}header,.card-heading,.export-bar,.pagination{display:flex;align-items:center;gap:12px}header,.card-heading{justify-content:space-between}header{flex-wrap:wrap;margin-bottom:24px}h1{font-size:24px;margin:0 0 8px}header p,.secondary{font-size:13px;line-height:1.7;color:var(--el-text-color-secondary)}header p{margin:0}.export-bar{margin:18px 0;flex-wrap:wrap;font-size:13px}.export-bar .el-input-number{width:150px}.audit-list{min-height:180px}.audit-card{background:var(--el-bg-color);border:1px solid var(--el-border-color-lighter);border-radius:6px;padding:20px;margin-bottom:14px}.reason{font-size:14px;line-height:1.7;white-space:pre-wrap;overflow-wrap:anywhere}.audit-card .secondary{overflow-wrap:anywhere}.audit-card details{font-size:13px}.audit-card summary{cursor:pointer;color:var(--el-color-primary)}.audit-card pre{padding:12px;background:var(--el-fill-color-light);white-space:pre-wrap;overflow-wrap:anywhere;font-size:12px;line-height:1.6}.pagination{justify-content:flex-end;flex-wrap:wrap;margin-top:20px}.pagination>.el-select{width:110px}@media(max-width:650px){.operations-audit{padding:16px}h1{font-size:22px}.audit-card{padding:16px}.card-heading{align-items:flex-start;flex-direction:column;gap:6px}.pagination{justify-content:center;gap:8px}.pagination :deep(.el-pagination){max-width:100%;padding:0}}</style>
