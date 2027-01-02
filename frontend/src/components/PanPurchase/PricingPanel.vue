<template>
  <section class="pricing-panel"><el-alert v-if="configError" :title="configError" type="error" :closable="false" show-icon /><el-alert v-if="error" :title="error" type="error" :closable="false" show-icon /><el-alert v-if="config && !config.enabled" title="站点尚未启用收费。可以维护资源价格，实际访问和购买仍按站点规则处理。" type="info" :closable="false" show-icon /><form class="list-tools" @submit.prevent><div class="wy-seg" role="group" aria-label="资源类型"><button v-for="item in ([['file', '文件'], ['share', '分享']] as const)" :key="item[0]" type="button" :class="{ 'is-active': kind === item[0] }" :aria-pressed="kind === item[0]" @click="pickKind(item[0])">{{ item[1] }}</button></div><el-input v-model="keyword" class="tools-search" placeholder="搜索资源名称" aria-label="资源名称" clearable enterkeyhint="search" @keyup.enter="search" @clear="search"><template #prefix><WyIcon :d="iSearch" /></template></el-input></form>
    <p class="secondary">可提前为私有或待审文件定价；价格不会改变可见范围和审核状态，实际购买仍须资源可访问。文件每次最多200项、分享100项。</p><div class="pricing-selection"><el-checkbox :model-value="allSelected" :indeterminate="someSelected && !allSelected" @change="value => selectPage(!!value)">选择当前页</el-checkbox><span>已选择 {{ selected.length }} / {{ limit }}</span><el-button v-if="selected.length" link @click="selected = []">清空选择</el-button></div>
    <div v-loading="loading" class="pricing-list"><el-empty v-if="!rows.length" description="没有可定价的资源" :image-size="70" /><div v-for="row in rows" :key="row.ref" class="pricing-row row-item"><el-checkbox :model-value="selected.some(item => item.ref === row.ref)" :disabled="selected.length >= limit && !selected.some(item => item.ref === row.ref)" :aria-label="`选择 ${row.name}`" @change="value => select(row, !!value)" /><FileTile :name="kind === 'file' ? row.name : ''" :size="40" /><div class="row-main"><strong>{{ row.name }}</strong><p>{{ row.details }}</p></div><span>{{ row.priceCents === undefined ? '当前价格未读取' : row.priceCents === 0 ? '免费' : paidMoney(row.priceCents) }}</span></div></div><el-pagination v-model:current-page="page" :page-size="10" :total="total" :pager-count="5" layout="prev, pager, next" @current-change="load" />
    <el-form class="price-form" label-position="top" @submit.prevent="save"><el-form-item label="选中资源的新价格（元）"><el-input-number v-model="priceYuan" :min="0" :precision="2" :step="1" controls-position="right" /><span class="secondary">0 表示取消收费。<template v-if="config">正价格范围 {{ paidMoney(config.minPriceCents) }}–{{ paidMoney(config.maxPriceCents) }}。</template></span></el-form-item><el-button type="primary" :disabled="!selected.length || !config" :loading="saving" @click="save">保存 {{ selected.length || '' }} 项价格</el-button></el-form><el-alert v-if="result" :type="result.failed.length ? 'warning' : 'success'" :title="`已保存 ${result.succeeded.length} 项${result.failed.length ? `，${result.failed.length} 项未成功` : ''}`" :closable="false" show-icon><p v-for="failure in result.failed" :key="failure.ref">{{ resultNames[failure.ref] || failure.ref }}：{{ failure.message }}</p></el-alert>
  </section>
</template>
<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import FileTile from '@/components/FileTile.vue'
import WyIcon from '@/components/WyIcon.vue'
import { iSearch } from '@/icons/line'
import { getPanFileLink, getPanFiles, formatFileSize } from '@/api/pan'
import { getShares } from '@/api/pan-shares'
import { getPaidConfig, paidMoney, savePaidPrices, type PaidConfig, type PaidKind } from '@/api/pan-paid'
import auth from '@/plugins/auth'
type Resource = { ref: string; name: string; details: string; priceCents?: number }
const kind = ref<PaidKind>('file'), keyword = ref(''), page = ref(1), total = ref(0), rows = ref<Resource[]>([]), selected = ref<Resource[]>([]), loading = ref(false), saving = ref(false), error = ref(''), config = ref<PaidConfig>(), configError = ref(''), priceYuan = ref(0), result = ref<{ succeeded: string[]; failed: { ref: string; message: string }[] }>(), resultNames = ref<Record<string, string>>({})
const limit = computed(() => kind.value === 'file' ? 200 : 100), allSelected = computed(() => !!rows.value.length && rows.value.every(row => selected.value.some(item => item.ref === row.ref))), someSelected = computed(() => rows.value.some(row => selected.value.some(item => item.ref === row.ref)))
let revision = 0
async function load() { const current = ++revision; loading.value = true; error.value = ''; try { if (kind.value === 'file') { const files = await getPanFiles({ pageNum: page.value, pageSize: 10, keyword: keyword.value }); const values: Resource[] = files.rows.filter(file => !file.deletedAt).map(file => ({ ref: file.fileId, name: file.name, details: formatFileSize(file.byteSize) })); if (auth.hasPermi('pan:file:edit')) { const prices = await Promise.allSettled(values.map(file => getPanFileLink(file.ref))); prices.forEach((value, index) => { if (value.status === 'fulfilled') values[index].priceCents = value.value.priceCents }) } if (current === revision) { rows.value = values; total.value = Number(files.total) } } else { const shares = await getShares({ pageNum: page.value, pageSize: 10, keyword: keyword.value, status: '' }); if (current === revision) { rows.value = shares.rows.map(share => ({ ref: share.code, name: share.title, details: `${share.fileCount} 个文件 · ${formatFileSize(share.totalBytes)}`, priceCents: (share as typeof share & { priceCents?: number }).priceCents })); total.value = Number(shares.total) } } } catch (failure) { if (current === revision) { error.value = failure instanceof Error ? failure.message : '读取失败'; rows.value = [] } } finally { if (current === revision) loading.value = false } }
function select(row: Resource, checked: boolean) { if (!checked) { selected.value = selected.value.filter(item => item.ref !== row.ref); return } if (selected.value.length < limit.value && !selected.value.some(item => item.ref === row.ref)) selected.value.push(row) }
function selectPage(checked: boolean) { for (const row of rows.value) select(row, checked) }
function search() { page.value = 1; void load() }
function changeKind() { selected.value = []; result.value = undefined; keyword.value = ''; search() }
function pickKind(value: PaidKind) { if (kind.value === value) return; kind.value = value; changeKind() }
async function save() { if (saving.value || !selected.value.length || !config.value) return; const cents = Math.round(Number(priceYuan.value || 0) * 100); if (!Number.isSafeInteger(cents) || cents < 0 || (cents > 0 && (cents < config.value.minPriceCents || cents > config.value.maxPriceCents))) { error.value = '价格须为0或位于站点允许的正价格范围'; return } saving.value = true; error.value = ''; const chosen = [...selected.value]; resultNames.value = Object.fromEntries(chosen.map(row => [row.ref, row.name])); try { result.value = await savePaidPrices(kind.value, chosen.map(row => row.ref), cents); selected.value = selected.value.filter(row => !result.value?.succeeded.includes(row.ref)); await load() } catch (failure) { error.value = failure instanceof Error ? failure.message : '价格保存失败' } finally { saving.value = false } }
onMounted(async () => { try { config.value = await getPaidConfig() } catch (failure) { configError.value = failure instanceof Error ? failure.message : '配置读取失败' } await load() }); onBeforeUnmount(() => { ++revision })
</script>
<style scoped>
.pricing-panel { min-width: 0; }
.pricing-panel > .el-alert { margin-bottom: 14px; }
.secondary { margin: 0 0 12px; color: var(--wy-muted); font-size: 13px; line-height: 1.7; }
.pricing-selection { display: flex; align-items: center; gap: 14px; min-height: 40px; padding: 0 12px; border-radius: 10px; background: var(--wy-soft); color: var(--wy-muted); font-size: 13px; }
.pricing-selection .el-button { margin-left: auto; }
.pricing-list { min-height: 140px; }
.pricing-row > .el-checkbox { margin: 0 0 0 12px; }
.pricing-row > span:last-child { color: var(--wy-regular); font-size: 13.5px; font-weight: 500; }
.price-form { display: flex; flex-wrap: wrap; align-items: flex-end; gap: 0 16px; margin-top: 14px; padding-top: 16px; border-top: 1px solid var(--wy-line); }
.price-form :deep(.el-form-item__content) { gap: 12px; }
.price-form .el-form-item { margin-bottom: 0; }
.price-form .secondary { margin: 0; }
.price-form > .el-button { margin-left: auto; }
.pricing-panel .el-pagination { justify-content: flex-end; margin-top: 12px; }
@media (max-width: 650px) { .pricing-row > .el-checkbox { margin: 0; } .pricing-panel .el-pagination { justify-content: center; padding: 0; } .price-form .secondary { display: block; width: 100%; } .price-form > .el-button { width: 100%; margin: 14px 0 0; } }
</style>
