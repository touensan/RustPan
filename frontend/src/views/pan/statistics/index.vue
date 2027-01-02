<template>
  <div class="app-container statistics-page">
    <header class="page-heading"><div><h1>{{ management ? '流量与任务' : '我的统计' }}</h1><p>{{ management ? '查看本站请求、响应字节和任务状态。' : '查看自己的文件分布和访问情况。' }}时间范围按 UTC 统计。</p></div><div class="heading-end"><div class="wy-seg range-seg" role="group" aria-label="统计时间范围"><button v-for="value in [7, 30, 90, 365]" :key="value" type="button" :class="{ 'is-active': days === value }" :aria-pressed="days === value" @click="pickDays(value)">{{ value }} 天</button></div><button class="icon-btn" type="button" aria-label="刷新" title="刷新" :disabled="loading" @click="load"><WyIcon :d="iRefresh" /></button></div></header>
    <el-alert v-if="error" :title="error" type="error" :closable="false" show-icon />
    <div v-loading="loading" class="stat-body">
      <section class="stat-strip" aria-label="概况"><div><span>文件数量</span><strong>{{ number(result?.files?.total) }}</strong><small>含回收站 {{ number(result?.files?.trashFiles) }} 个</small></div><div><span>文件总大小</span><strong>{{ bytes(result?.files?.logicalBytes || 0) }}</strong><small>按原文件大小合计</small></div><div><span>下载次数</span><strong>{{ number(result?.summary?.fullDownloads) }}</strong><small>最近 {{ days }} 天</small></div><div><span>本站响应</span><strong>{{ bytes(result?.summary?.emittedBytes || 0) }}</strong><small>最近 {{ days }} 天</small></div></section>

      <section class="list-card">
        <div class="list-tools"><h2>每日趋势</h2><div class="tools-end"><div class="wy-seg metric-seg" role="group" aria-label="趋势指标"><button v-for="item in trendMetrics" :key="item.key" type="button" :class="{ 'is-active': metric === item.key }" :aria-pressed="metric === item.key" @click="metric = item.key">{{ item.label }}</button></div></div></div>
        <DayBars :rows="trendRows" :days="days" :label="trendMetric.label" :format="trendMetric.format" />
        <details class="table-view"><summary>查看每日数据</summary><el-table :data="trend" max-height="440"><el-table-column prop="day" label="日期（UTC）" min-width="130" /><el-table-column prop="requests" label="请求" min-width="95" /><el-table-column prop="fullDownloads" label="下载次数" min-width="105" /><el-table-column prop="rangeRequests" label="Range分段" min-width="105" /><el-table-column label="本站响应" min-width="130"><template #default="{ row }">{{ bytes(row.emittedBytes) }}</template></el-table-column></el-table></details>
        <p v-if="result" class="foot-note">{{ result.downloadDefinition }}</p>
      </section>

      <div class="two-cols">
        <section class="list-card"><div class="list-tools"><h2>文件类型</h2></div>
          <el-empty v-if="!result?.types?.length" description="暂无文件" :image-size="72" />
          <div v-for="type in result?.types || []" :key="type.category" class="category"><FileTile :kind="tileKind(type.category)" :size="36" /><div><p><b>{{ categoryLabel(type.category) }}</b><span>{{ number(type.files) }} 个 · {{ bytes(type.bytes) }}</span></p><el-progress :percentage="typePercent(type)" :show-text="false" :stroke-width="5" /></div></div>
        </section>
        <section class="list-card"><div class="list-tools"><h2>请求口径</h2></div>
          <dl class="kv-list"><div><dt>Range 分段响应</dt><dd>{{ number(result?.summary?.rangeRequests) }}</dd></div><div><dt>预览响应</dt><dd>{{ number(result?.summary?.previews) }}</dd></div><div><dt>HEAD 请求</dt><dd>{{ number(result?.summary?.headRequests) }}</dd></div><div><dt>失败或中断响应</dt><dd>{{ number(result?.summary?.failedStreams) }}</dd></div></dl>
          <p class="foot-note">{{ result?.byteDefinition }}</p>
        </section>
      </div>

      <section class="list-card"><div class="list-tools"><h2>文件下载排行</h2></div>
        <el-empty v-if="!result?.fileTraffic?.length" description="暂无下载记录" :image-size="72" />
        <el-table v-else :data="result.fileTraffic" max-height="440"><el-table-column label="文件" min-width="220"><template #default="{ row }"><div class="cell-media"><FileTile :name="row.name" :size="34" /><div class="cell-two"><strong :title="row.name">{{ row.name }}</strong></div></div></template></el-table-column><el-table-column prop="downloads" label="下载次数" min-width="90" /><el-table-column prop="requests" label="访问请求" min-width="90" /><el-table-column label="本站响应" min-width="100"><template #default="{ row }">{{ bytes(row.emittedBytes) }}</template></el-table-column></el-table>
        <p class="foot-note">R2 文件的下载次数按本站成功签发下载跳转计算；真实传输字节由 Cloudflare 汇总，不追踪下载者。</p>
      </section>

      <section v-if="management" class="list-card"><div class="list-tools"><h2>Cloudflare R2 流量</h2><span class="tools-note">最近 {{ result?.r2?.days || Math.min(days, 30) }} 天<template v-if="result?.r2?.available"> · 实时数据，5 分钟缓存</template></span></div>
        <el-alert v-if="!result?.r2?.available" :title="result?.r2?.message || 'R2统计暂不可用'" type="warning" :closable="false" show-icon />
        <template v-else><div class="stat-strip is-inner"><div><span>实际响应流量</span><strong>{{ bytes(result.r2.responseBytes) }}</strong></div><div><span>读取请求</span><strong>{{ number(result.r2.readRequests) }}</strong></div><div><span>Range 请求</span><strong>{{ number(result.r2.rangeRequests) }}</strong></div><div><span>错误请求</span><strong>{{ number(result.r2.errors) }}</strong></div></div><el-table :data="result.r2.buckets || []"><el-table-column prop="name" label="存储桶" min-width="210" /><el-table-column label="实际响应" min-width="130"><template #default="{ row }">{{ bytes(row.responseBytes) }}</template></el-table-column><el-table-column label="读取请求" min-width="105"><template #default="{ row }">{{ number(row.readRequests) }}</template></el-table-column><el-table-column label="对象数量" min-width="105"><template #default="{ row }">{{ number(row.storage?.objectCount) }}</template></el-table-column><el-table-column label="存储容量" min-width="120"><template #default="{ row }">{{ bytes(row.storage?.payloadBytes || 0) }}</template></el-table-column></el-table><p class="foot-note">{{ result.r2.definition }}。更新时间：{{ result.r2.updatedAt }}</p></template>
      </section>

      <section v-if="management" class="list-card"><div class="list-tools"><h2>最近窗口排行</h2><div class="tools-end"><el-select v-model="hours" class="hours-select" aria-label="流量窗口" @change="load"><el-option v-for="value in [1, 6, 24, 168]" :key="value" :value="value" :label="`最近 ${value} 小时`" /></el-select></div></div>
        <el-tabs v-model="tab"><el-tab-pane v-for="item in [['ips', '来源IP'], ['sources', '来源站点'], ['urls', '访问路径']]" :key="item[0]" :name="item[0]" :label="item[1]"><el-table :data="result?.[item[0]] || []"><el-table-column label="来源" min-width="220"><template #default="{ row }"><span class="source">{{ row.label || '直接访问 / 无来源' }}</span></template></el-table-column><el-table-column prop="requests" label="请求数" width="100" /><el-table-column label="响应字节" min-width="120"><template #default="{ row }">{{ bytes(row.emittedBytes) }}</template></el-table-column></el-table></el-tab-pane><el-tab-pane label="离线队列" name="tasks"><el-table :data="result?.tasks || []"><el-table-column prop="status" label="状态" /><el-table-column prop="tasks" label="任务数" /></el-table></el-tab-pane></el-tabs>
        <p class="foot-note">应用记录保留 {{ result?.eventRetentionDays || 7 }} 天，窗口排行最多20项；不包含被上游代理直接拒绝的请求。队列拥塞或数据库故障丢弃事件：{{ result?.droppedEvents || 0 }}。</p>
      </section>
    </div>
  </div>
</template>
<script setup lang="ts">
import { computed, onMounted, onBeforeUnmount, ref } from 'vue'
import DayBars from '@/components/DayBars.vue'
import FileTile from '@/components/FileTile.vue'
import WyIcon from '@/components/WyIcon.vue'
import { iRefresh } from '@/icons/line'
import { automationRequest, bytes, messageOf } from '@/api/pan-automation'
const props = defineProps<{ management?: boolean }>()
const result = ref<any>(null), loading = ref(false), error = ref(''), days = ref(30), hours = ref(24), tab = ref('ips')
const number = (value: unknown) => Number(value || 0).toLocaleString('zh-CN')
const trend = computed(() => [...(result.value?.trend || [])].reverse())
type TrendKey = 'requests' | 'fullDownloads' | 'emittedBytes'
const metric = ref<TrendKey>('requests')
const trendMetrics: { key: TrendKey; label: string; format: (value: number) => string }[] = [{ key: 'requests', label: '请求', format: number }, { key: 'fullDownloads', label: '下载', format: number }, { key: 'emittedBytes', label: '响应', format: value => bytes(value) }]
const trendMetric = computed(() => trendMetrics.find(item => item.key === metric.value)!)
const trendRows = computed(() => (result.value?.trend || []).map((row: any) => ({ day: String(row.day), value: Number(row[metric.value]) || 0 })))
const tileKind = (category: string) => ({ 图片: 'image', 视频: 'video', 音频: 'audio', 文档: 'document', 压缩包: 'archive', text: 'document' } as Record<string, string>)[category] || category
function pickDays(value: number) { if (days.value === value) return; days.value = value; void load() }
const typePercent = (type: any) => { const total = (result.value?.types || []).reduce((sum: number, item: any) => sum + Number(item.bytes), 0); return total ? Math.min(100, Math.round(Number(type.bytes) / total * 100)) : 0 }
const categoryLabel = (value: string) => ({ image: '图片', video: '视频', audio: '音频', document: '文档', archive: '压缩包', text: '文本', other: '其他', unknown: '其他' } as Record<string, string>)[value] || value
let revision = 0
async function load() { const current = ++revision; loading.value = true; error.value = ''; try { const response = await automationRequest('GET', props.management ? '/pan/manage/traffic' : '/pan/statistics', undefined, { days: days.value, hours: hours.value }); if (current === revision) result.value = response.data } catch (failure) { if (current === revision) error.value = messageOf(failure) } finally { if (current === revision) loading.value = false } }
onMounted(load); onBeforeUnmount(() => { ++revision })
</script>
<style scoped lang="scss">
.page-heading { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 12px; }
.heading-end { display: flex; align-items: center; gap: 6px; }
.range-seg { --wy-soft-strong: #e8eaee; }
html.dark .range-seg { --wy-soft-strong: #20242b; }
.metric-seg > button { min-height: 28px; }
.stat-body { display: grid; grid-template-columns: minmax(0, 1fr); gap: var(--wy-gap); }
.stat-body > .stat-strip { margin: 0 !important; }
.two-cols { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); gap: var(--wy-gap); }
.category { display: flex; align-items: center; gap: 12px; padding: 9px 0; }
.category > div { flex: 1; min-width: 0; }
.category p { display: flex; justify-content: space-between; gap: 12px; margin: 0 0 6px; font-size: 13.5px; line-height: 20px; }
.category b { font-weight: 600; }
.category p span { color: var(--wy-muted); font-size: 13px; }
.foot-note { margin: 12px 0 0; color: var(--wy-muted); font-size: 12.5px; line-height: 1.65; }
.table-view { margin-top: 10px; }
.table-view summary { display: inline-block; padding: 4px 0; color: var(--wy-accent-ink); font-size: 13px; cursor: pointer; }
.table-view .el-table { margin-top: 6px; }
.is-inner { margin-bottom: 12px !important; padding: 0 !important; border-radius: 12px !important; background: var(--wy-soft) !important; box-shadow: none !important; }
.hours-select { width: 140px; }
.source { overflow-wrap: anywhere; }
@media (max-width: 900px) { .two-cols { grid-template-columns: minmax(0, 1fr); } }
@media (max-width: 700px) { .heading-end { width: 100%; } .range-seg { flex: 1; } .range-seg > button { flex: 1; } }
</style>
