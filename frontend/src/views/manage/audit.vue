<template>
  <div class="app-container operations-audit">
    <header class="page-heading"><div><h1>运营审计</h1><p>查看账号维护、授权撤销、只读模拟和报表导出的操作者与原因。</p></div></header>
    <el-alert v-if="error" :title="error" type="error" :closable="false" show-icon />
    <section class="list-card">
      <div class="list-tools"><span class="tools-note">共 {{ total }} 条记录</span><div class="tools-end"><template v-if="canExport"><span v-if="hasMore" class="tools-note">还有后续记录，请增加导出页继续</span><span class="tools-note wide-only">导出第</span><el-input-number v-model="exportPage" :min="1" :max="1000000" :precision="0" controls-position="right" aria-label="审计导出页（每页最多 10000 行）" title="每页最多 10000 行" /><span class="tools-note wide-only">页</span><el-button :loading="exporting" @click="download"><WyIcon v-if="!exporting" :d="iDownload" /><span>导出 CSV</span></el-button></template><button class="icon-btn" type="button" aria-label="刷新" title="刷新" :disabled="loading" @click="load"><WyIcon :d="iRefresh" /></button></div></div>
      <div v-loading="loading" class="row-list">
        <el-empty v-if="!rows.length" :description="error ? '加载失败，请重试' : '暂无运营审计记录'" :image-size="72" />
        <article v-for="record in rows" :key="record.auditId" class="row-item is-top">
          <span class="kind-tile"><WyIcon :d="actionIcon(record.action)" /></span>
          <div class="row-main"><div class="row-title"><strong>{{ actionLabel(record.action) }}</strong><time>{{ dateText(record.createdAt) }}</time></div><p>{{ record.actorName || record.actorId }} · {{ targetLabel(record.targetType) }} {{ record.targetId }} · 记录 #{{ record.auditId }}</p><p v-if="record.reason" class="row-text">{{ record.reason }}</p><details v-if="record.detailsJson"><summary>查看变更摘要</summary><pre>{{ details(record.detailsJson) }}</pre></details></div>
        </article>
      </div>
      <div v-if="total > 10" class="pagination"><el-select v-model="pageSize" aria-label="每页审计数量" @change="search"><el-option v-for="size in [10,20,50,100]" :key="size" :value="size" :label="`${size} 条/页`" /></el-select><el-pagination v-model:current-page="page" hide-on-single-page :page-size="pageSize" :total="total" :pager-count="5" layout="prev, pager, next" @current-change="load" /></div>
    </section>
  </div>
</template>
<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import WyIcon from '@/components/WyIcon.vue'
import { iDownload, iEye, iKey, iRefresh, iShield, iUser } from '@/icons/line'
import { ElMessage } from 'element-plus'
import auth from '@/plugins/auth'
import { exportOperations, getOperationsAudit, type OperationsAudit } from '@/api/pan-operations'
import { formatPanTime } from '@/utils/pan-time'
const rows = ref<OperationsAudit[]>([]), total = ref(0), page = ref(1), pageSize = ref(10), loading = ref(false), error = ref(''), exporting = ref(false), exportPage = ref(1), hasMore = ref(false)
const canExport = computed(() => auth.hasPermiAnd(['pan:manage:export', 'pan:manage:audit:list']))
const actionLabel = (value: string) => ({ 'user.update': '维护用户状态与用户组', 'api.revoke': '撤销用户 API Key', 'support.start': '发起只读模拟查看', 'support.end': '结束只读模拟查看', 'report.export': '导出业务数据' } as Record<string, string>)[value] || value
const actionIcon = (value: string) => value.startsWith('user.') ? iUser : value.startsWith('api.') ? iKey : value.startsWith('support.') ? iEye : value.startsWith('report.') ? iDownload : iShield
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
<style scoped>
.row-title { justify-content: space-between; }
.row-title time { flex: 0 0 auto; color: var(--wy-muted); font-size: 12.5px; }
.list-tools .el-input-number { width: 104px; }
details { margin-top: 6px; font-size: 13px; }
summary { display: inline-block; color: var(--wy-accent-ink); cursor: pointer; }
pre { margin: 8px 0 0; padding: 12px 14px; border-radius: 10px; background: var(--wy-soft); font-size: 12px; line-height: 1.6; white-space: pre-wrap; overflow-wrap: anywhere; }
@media (max-width: 700px) { .wide-only { display: none; } .list-tools > .tools-note { display: none; } .list-tools .tools-end { width: 100%; } .list-tools .icon-btn { margin-left: auto; } .row-title { display: block; } }
</style>
