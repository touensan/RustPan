<template>
  <div class="app-container monitor-page">
    <header class="page-heading">
      <div><h1>服务监控</h1><p>查看当前主机、Rust 进程与磁盘的实时资源状态。</p></div>
      <div class="heading-actions"><span v-if="server.collectedAt" class="collected-at">采集于 {{ server.collectedAt }}</span><el-button :icon="Refresh" :loading="loading" @click="getList">刷新数据</el-button></div>
    </header>
    <el-alert v-if="error" :title="error" type="error" :closable="false" show-icon class="monitor-alert" />

    <section v-loading="loading" class="metric-grid" aria-label="资源概况">
      <article class="metric-card"><div class="metric-top"><span>CPU 总使用率</span><el-icon><Cpu /></el-icon></div><strong>{{ percent(server.cpu?.used) }}</strong><el-progress :percentage="number(server.cpu?.used)" :stroke-width="5" :show-text="false" /><small>{{ server.cpu?.cpuNum || '—' }} 个逻辑核心 · 空闲 {{ percent(server.cpu?.free) }}</small></article>
      <article class="metric-card"><div class="metric-top"><span>主机内存</span><el-icon><Tickets /></el-icon></div><strong>{{ percent(server.mem?.usage) }}</strong><el-progress :percentage="number(server.mem?.usage)" :stroke-width="5" :show-text="false" :status="number(server.mem?.usage) > 85 ? 'exception' : undefined" /><small>已用 {{ server.mem?.used ?? '—' }} GB / {{ server.mem?.total ?? '—' }} GB</small></article>
      <article class="metric-card"><div class="metric-top"><span>Rust 进程内存</span><el-icon><CoffeeCup /></el-icon></div><strong>{{ memory(server.jvm?.used) }}</strong><el-progress :percentage="number(server.jvm?.usage)" :stroke-width="5" :show-text="false" /><small>占主机内存 {{ percent(server.jvm?.usage) }} · 虚拟内存 {{ memory(server.jvm?.total) }}</small></article>
      <article class="metric-card"><div class="metric-top"><span>本次运行时长</span><el-icon><Timer /></el-icon></div><strong class="uptime">{{ server.jvm?.runTime || '—' }}</strong><small>{{ server.jvm?.startTime ? `启动于 ${server.jvm.startTime}` : '正在读取启动时间' }}</small></article>
    </section>

    <div class="information-grid">
      <el-card shadow="never" class="info-card"><template #header><div class="card-heading"><span><el-icon><Monitor /></el-icon>服务器信息</span><el-tag type="success">在线</el-tag></div></template><dl class="info-list"><div><dt>服务器名称</dt><dd>{{ server.sys?.computerName || '—' }}</dd></div><div><dt>操作系统</dt><dd>{{ server.sys?.osName || '—' }}</dd></div><div><dt>系统架构</dt><dd>{{ server.sys?.osArch || '—' }}</dd></div><div><dt>网络出口</dt><dd>{{ server.sys?.computerIp || '由反向代理管理' }}</dd></div></dl></el-card>
      <el-card shadow="never" class="info-card"><template #header><div class="card-heading"><span><el-icon><CoffeeCup /></el-icon>Rust 运行时</span><el-tag effect="plain">v{{ server.jvm?.version || '—' }}</el-tag></div></template><dl class="info-list"><div><dt>运行环境</dt><dd>{{ server.jvm?.name || 'Rust / Axum' }}</dd></div><div><dt>可执行文件</dt><dd class="path-value" :title="server.jvm?.home">{{ server.jvm?.home || '—' }}</dd></div><div><dt>工作目录</dt><dd class="path-value" :title="server.sys?.userDir">{{ server.sys?.userDir || '—' }}</dd></div><div><dt>启动参数</dt><dd>{{ server.jvm?.inputArgs || '已隐藏' }}</dd></div></dl></el-card>
    </div>

    <el-card shadow="never" class="disk-card"><template #header><div class="card-heading"><span><el-icon><MessageBox /></el-icon>磁盘状态</span><span class="card-note">仅显示当前进程可见的挂载点</span></div></template><el-table :data="server.sysFiles || []"><el-table-column prop="dirName" label="挂载路径" min-width="160" show-overflow-tooltip /><el-table-column prop="sysTypeName" label="文件系统" width="120" /><el-table-column prop="typeName" label="类型" width="120" /><el-table-column prop="total" label="总容量" width="120" /><el-table-column prop="used" label="已使用" width="120" /><el-table-column prop="free" label="可用" width="120" /><el-table-column label="使用率" min-width="180"><template #default="{ row }"><div class="disk-usage"><el-progress :percentage="number(row.usage)" :stroke-width="7" :show-text="false" :status="number(row.usage) > 90 ? 'exception' : undefined" /><span>{{ percent(row.usage) }}</span></div></template></el-table-column><template #empty><el-empty description="没有可显示的磁盘挂载点" :image-size="64" /></template></el-table></el-card>
  </div>
</template>

<script setup lang="ts">
import { getServer } from '@/api/monitor/server'
import { CoffeeCup, Cpu, MessageBox, Monitor, Refresh, Tickets, Timer } from '@element-plus/icons-vue'
const server = ref<any>({}), loading = ref(false), error = ref('')
let revision = 0
const number = (value: unknown) => Math.min(100, Math.max(0, Number(value) || 0))
const percent = (value: unknown) => value === null || value === undefined || value === '' ? '—' : `${Number(value).toFixed(2).replace(/\.00$/, '')}%`
const memory = (value: unknown) => value === null || value === undefined || value === '' ? '—' : `${Number(value).toFixed(2).replace(/\.00$/, '')} MB`
async function getList() { const current = ++revision; loading.value = true; error.value = ''; try { const response = await getServer(); if (current === revision) server.value = response.data || {} } catch (failure) { if (current === revision) error.value = failure instanceof Error ? failure.message : '服务监控数据加载失败，请重试' } finally { if (current === revision) loading.value = false } }
onMounted(getList)
onBeforeUnmount(() => { ++revision })
</script>

<style scoped lang="scss">
.monitor-page { min-width: 0; }
.page-heading, .heading-actions, .metric-top, .card-heading, .disk-usage { display: flex; align-items: center; }
.page-heading { justify-content: space-between; gap: 12px 24px; }
.heading-actions { flex-wrap: wrap; justify-content: flex-end; gap: 12px; }
.collected-at, .card-note { margin: 0; color: var(--wy-muted); font-size: 13px; }

/* 四项资源并排在一张卡里 */
.metric-grid { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); min-height: 150px; padding: 10px 0; border-radius: var(--wy-r-lg); background: var(--wy-surface); box-shadow: var(--wy-shadow); }
.metric-card { position: relative; min-width: 0; padding: 12px 22px; }
.metric-card + .metric-card::before { content: ''; position: absolute; top: 14px; bottom: 14px; left: 0; width: 1px; background: var(--wy-line); }
.metric-top { justify-content: space-between; color: var(--wy-muted); font-size: 13px; }
.metric-top .el-icon, .card-heading .el-icon { color: var(--wy-muted); font-size: 18px; }
.metric-card strong { display: block; margin: 8px 0 12px; overflow: hidden; font-size: 26px; font-weight: 650; line-height: 34px; letter-spacing: -.01em; text-overflow: ellipsis; white-space: nowrap; font-variant-numeric: tabular-nums; }
.metric-card strong.uptime { font-size: 20px; }
.metric-card small { display: block; margin-top: 10px; color: var(--wy-muted); font-size: 12px; line-height: 1.55; }
.information-grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: var(--wy-gap); margin-top: var(--wy-gap); }
.card-heading { justify-content: space-between; gap: 12px; }
.card-heading > span:first-child { display: inline-flex; align-items: center; gap: 8px; font-weight: 600; }
.info-list { margin: 0; }
.info-list > div { display: flex; justify-content: space-between; gap: 16px; padding: 11px 0; border-top: 1px solid var(--wy-line); font-size: 13.5px; line-height: 20px; }
.info-list > div:first-child { border-top: 0; }
.info-list dt { flex: 0 0 auto; color: var(--wy-muted); }
.info-list dd { min-width: 0; margin: 0; font-weight: 500; text-align: right; overflow-wrap: anywhere; }
.path-value { font-family: ui-monospace, SFMono-Regular, Consolas, monospace; font-size: 13px; }
.disk-card { margin-top: var(--wy-gap); }
.disk-usage { gap: 12px; }
.disk-usage .el-progress { flex: 1; min-width: 70px; }
.disk-usage span { width: 48px; color: var(--wy-muted); font-size: 12px; text-align: right; }
@media (max-width: 1000px) {
  .metric-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .metric-card:nth-child(odd)::before { display: none; }
}
@media (max-width: 720px) {
  .collected-at, .card-note { display: none; }
  .information-grid { grid-template-columns: minmax(0, 1fr); }
  .metric-grid { border-radius: 16px; padding: 6px 0; }
  .metric-card { padding: 12px 14px; }
  .metric-card strong { margin: 4px 0 8px; font-size: 21px; line-height: 30px; }
  .metric-card strong.uptime { font-size: 16px; }
}
</style>
