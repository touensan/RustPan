<template>
  <div class="app-container operations-page">
    <header class="page-heading"><div><h1>运行诊断</h1><p>检查站点连接、处理队列与功能状态。</p></div><el-button :loading="loading" @click="load"><WyIcon v-if="!loading" :d="iRefresh" /><span>刷新诊断</span></el-button></header>
    <el-alert v-if="error" :title="error" type="error" :closable="false" show-icon />
    <div v-loading="loading" class="diagnostics"><template v-if="diagnostics">
      <section class="stat-strip" aria-label="运行概况"><div><span>当前版本</span><strong>{{ diagnostics.version }}</strong><small>{{ diagnostics.initializationLocked ? '安装入口已锁定' : '安装入口尚未锁定' }}</small></div><div><span>运行时间</span><strong>{{ uptime(diagnostics.uptimeSeconds) }}</strong><small>自上次启动</small></div><div><span>数据库</span><strong>{{ diagnostics.database.connected ? '连接正常' : '无法连接' }}</strong><small>{{ diagnostics.database.idleConnections }} 空闲 / 共 {{ diagnostics.database.poolSize }} 个连接</small></div><div><span>已执行迁移</span><strong>{{ diagnostics.database.migrationsApplied }}</strong><small>数据库结构版本</small></div></section>
      <el-alert v-if="!diagnostics.initializationLocked" title="初始化尚未锁定，请检查站点安装状态。" type="warning" :closable="false" show-icon />
      <div class="two-cols">
        <section class="list-card"><div class="list-tools"><h2>目录状态</h2></div><dl class="kv-list"><div v-for="directory in diagnostics.directories" :key="directory.name"><dt class="is-strong">{{ directory.name }}</dt><dd><el-tag size="small" :type="directory.exists && directory.writable ? 'success' : 'danger'">{{ !directory.exists ? '目录不存在' : directory.writable ? '可读写' : '不可写入' }}</el-tag></dd></div></dl><el-empty v-if="!diagnostics.directories.length" description="没有目录诊断结果" :image-size="60" /></section>
        <section class="list-card"><div class="list-tools"><h2>处理队列</h2></div><dl class="kv-list"><div v-for="worker in diagnostics.workers" :key="worker.name"><dt class="is-strong">{{ worker.name }}<small>排队 {{ worker.queued }} · 处理中 {{ worker.processing }}</small></dt><dd><el-tag size="small" :type="worker.enabled ? 'success' : 'info'">{{ worker.enabled ? '已启用' : '未启用' }}</el-tag></dd></div></dl><el-empty v-if="!diagnostics.workers.length" description="暂无队列信息" :image-size="60" /></section>
      </div>
      <section class="list-card"><div class="list-tools"><h2>功能状态</h2><span class="tools-note">已启用 {{ diagnostics.modules.filter(item => item.enabled).length }} / {{ diagnostics.modules.length }}</span></div>
        <div class="module-grid"><article v-for="module in diagnostics.modules" :key="module.name"><div><strong>{{ module.name }}</strong><el-tag size="small" :type="module.enabled ? 'success' : 'info'">{{ module.enabled ? '已启用' : '未启用' }}</el-tag></div><p>{{ module.detail }}</p><router-link v-if="validRoute(module.route)" :to="module.route">查看设置</router-link></article></div>
      </section>
    </template></div>
    <section v-if="exportKinds.length" class="list-card"><div class="list-tools"><h2>导出业务数据</h2></div><p class="secondary">导出当前权限范围内的数据，每页最多 10000 行，CSV 包含业务资料，请按用途妥善保管。</p><div class="export-actions"><el-select v-model="exportKind" aria-label="导出内容" @change="exportPage = 1"><el-option v-for="kind in exportKinds" :key="kind.value" :label="kind.label" :value="kind.value" /></el-select><label><span class="secondary">第几页</span><el-input-number v-model="exportPage" :min="1" :max="1000000" :precision="0" controls-position="right" aria-label="导出页" /></label><el-button type="primary" :loading="exporting" @click="download"><WyIcon v-if="!exporting" :d="iDownload" /><span>导出 CSV</span></el-button></div><el-alert v-if="exportMore" title="还有后续数据，请增加导出页继续下载。" type="info" :closable="false" /><el-alert v-if="exportError" :title="exportError" type="error" :closable="false" show-icon /></section>
    <TransferConfig />
  </div>
</template>
<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import WyIcon from '@/components/WyIcon.vue'
import { iDownload, iRefresh } from '@/icons/line'
import { ElMessage } from 'element-plus'
import auth from '@/plugins/auth'
import TransferConfig from '@/components/TransferConfig.vue'
import { exportOperations, getDiagnostics, type Diagnostics, type ExportKind } from '@/api/pan-operations'
const diagnostics = ref<Diagnostics>(), loading = ref(false), error = ref(''), exporting = ref(false), exportError = ref(''), exportKind = ref<ExportKind>('files'), exportPage = ref(1), exportMore = ref(false)
const kinds = [{ value: 'files' as const, label: '文件', permission: 'pan:manage:file:list' }, { value: 'users' as const, label: '用户', permission: 'pan:manage:user:list' }, { value: 'orders' as const, label: '订单', permission: 'pan:billing:manage' }, { value: 'shares' as const, label: '分享', permission: 'pan:manage:share:list' }, { value: 'audit' as const, label: '审计记录', permission: 'pan:manage:audit:list' }]
const exportKinds = computed(() => auth.hasPermi('pan:manage:export') ? kinds.filter(kind => auth.hasPermi(kind.permission)) : [])
const message = (failure: unknown) => failure instanceof Error ? failure.message : '操作失败，请重试'
const validRoute = (value: string) => value?.startsWith('/') && !value.startsWith('//') && !value.includes('\\')
const uptime = (seconds: number) => seconds < 3600 ? `${Math.floor(seconds / 60)} 分钟` : seconds < 86400 ? `${Math.floor(seconds / 3600)} 小时` : `${Math.floor(seconds / 86400)} 天 ${Math.floor(seconds % 86400 / 3600)} 小时`
let revision = 0
async function load() { const current = ++revision; loading.value = true; error.value = ''; try { const data = await getDiagnostics(); if (current === revision) diagnostics.value = data } catch (failure) { if (current === revision) error.value = message(failure) } finally { if (current === revision) loading.value = false } }
async function download() { if (exporting.value || !exportKinds.value.some(kind => kind.value === exportKind.value)) return; exporting.value = true; exportError.value = ''; try { const result = await exportOperations(exportKind.value, exportPage.value); exportMore.value = result.hasMore; ElMessage.success(`第 ${result.page} 页导出下载已开始`) } catch (failure) { exportError.value = message(failure) } finally { exporting.value = false } }
onMounted(() => { if (exportKinds.value[0]) exportKind.value = exportKinds.value[0].value; void load() }); onBeforeUnmount(() => { ++revision })
</script>
<style scoped>
.operations-page { display: grid; grid-template-columns: minmax(0, 1fr); gap: var(--wy-gap); }
.page-heading { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 12px; margin-bottom: 0 !important; }
.operations-page > .el-alert, .diagnostics > .stat-strip { margin: 0 !important; }
.diagnostics { display: grid; grid-template-columns: minmax(0, 1fr); gap: var(--wy-gap); min-height: 160px; }
.two-cols { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); gap: var(--wy-gap); }
.kv-list .is-strong { flex: 1; min-width: 0; color: var(--wy-text) !important; font-weight: 500; overflow-wrap: anywhere; }
.kv-list small { display: block; color: var(--wy-muted); font-size: 12.5px; font-weight: 400; }
.module-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(280px, 1fr)); gap: 12px; }
.module-grid article { display: flex; flex-direction: column; padding: 14px 16px; border: 1px solid var(--wy-line); border-radius: 14px; }
.module-grid article > div { display: flex; align-items: center; justify-content: space-between; gap: 10px; }
.module-grid strong { font-size: 14px; font-weight: 600; }
.module-grid p { flex: 1; margin: 4px 0 8px; color: var(--wy-muted); font-size: 13px; line-height: 1.6; overflow-wrap: anywhere; }
.module-grid a { align-self: flex-start; color: var(--wy-accent-ink); font-size: 13px; font-weight: 500; }
.secondary { margin: 0; color: var(--wy-muted); font-size: 13px; line-height: 1.7; }
.export-actions { display: flex; flex-wrap: wrap; align-items: center; gap: 12px; margin-top: 14px; }
.export-actions .el-select { width: 180px; }
.export-actions label { display: flex; align-items: center; gap: 8px; }
.list-card > .el-alert { margin-top: 12px; }
@media (max-width: 760px) { .two-cols { grid-template-columns: minmax(0, 1fr); } .export-actions > * { flex: 1 1 100%; } .export-actions label .el-input-number { flex: 1; } }
</style>
