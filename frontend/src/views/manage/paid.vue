<template>
  <div class="app-container paid-management">
    <header class="page-heading"><div><h1>付费资源与收益</h1><p>核对资源购买、访问授权与收益分录，维护新订单的收费规则。</p></div></header>
    <el-tabs v-model="tab" @tab-change="changeTab"><el-tab-pane label="购买订单" name="orders" /><el-tab-pane label="收益分录" name="earnings" /><el-tab-pane label="访问授权" name="grants" /><el-tab-pane label="收费配置" name="config" /></el-tabs>
    <el-alert v-if="error" :title="error" type="error" :closable="false" show-icon />
    <el-card v-if="tab === 'config'" v-loading="loading" shadow="never"><el-form v-if="configuration" label-position="top" class="config-form" @submit.prevent="saveConfig"><el-form-item label="开放新的资源购买"><el-switch v-model="configuration.enabled" :disabled="!can('configure') || saving" /></el-form-item><p class="secondary">关闭后停止新购买，既有购买授权继续受资源访问规则约束。修改比例只影响新订单，历史订单按下单快照保留。</p><div class="form-grid"><el-form-item label="平台费比例（%）"><el-input-number v-model="platformPercent" :min="0" :max="100" :precision="2" :disabled="!can('configure')" /></el-form-item><el-form-item label="推荐费比例（%）"><el-input-number v-model="referralPercent" :min="0" :max="100" :precision="2" :disabled="!can('configure')" /></el-form-item><el-form-item label="最低正价格（元）"><el-input-number v-model="minYuan" :min="0.01" :max="10000" :precision="2" :disabled="!can('configure')" /></el-form-item><el-form-item label="最高价格（元）"><el-input-number v-model="maxYuan" :min="0.01" :max="10000" :precision="2" :disabled="!can('configure')" /></el-form-item></div><el-alert title="推荐费从平台费内支付，不能超过平台费比例。资源价格为0表示免费。" type="info" :closable="false" show-icon /><el-button v-if="can('configure')" type="primary" :loading="saving" @click="saveConfig">保存收费配置</el-button><p v-else class="secondary">当前账号仅可查看收费配置。</p></el-form></el-card>
    <template v-else>
      <section v-if="tab === 'earnings' && summary" class="stat-strip" aria-label="收益概况"><div v-for="metric in metrics" :key="metric.key"><span>{{ metric.label }}</span><strong>{{ paidMoney(summary[metric.key]) }}</strong></div></section>
      <section class="list-card">
        <div class="list-tools"><h2>{{ { orders: '购买订单', earnings: '收益分录', grants: '访问授权' }[tab] }}</h2><span class="tools-note">共 {{ total }} 条</span><div class="tools-end"><button class="icon-btn" type="button" aria-label="刷新" title="刷新" :disabled="loading" @click="load"><WyIcon :d="iRefresh" /></button></div></div>
        <div v-loading="loading" class="row-list">
          <el-empty v-if="!rows.length" :description="error ? '加载失败，请重试' : '暂无记录'" :image-size="72" />
          <article v-for="(row, index) in rows" :key="`${row.orderId}-${index}`" class="row-item is-stack">
            <template v-if="tab === 'orders'">
              <FileTile :name="row.name || ''" :size="42" />
              <div class="row-main"><div class="row-title"><strong :title="row.name">{{ row.name }}</strong><el-tag size="small" :type="row.status === 'fulfilled' ? 'success' : 'warning'">{{ row.status === 'fulfilled' ? row.grantActive ? '授权有效' : '授权已失效' : '待确认' }}</el-tag></div><p>{{ row.buyerUserId ? `买家 #${row.buyerUserId}` : '游客购买' }} · 作者 #{{ row.ownerUserId }} · {{ paidMethod(row.payType) }} · {{ dateText(row.createdAt) }}</p><p>{{ row.orderId }}</p><p v-if="row.lastError" class="row-error">{{ row.lastError }}</p></div>
              <div class="row-side"><span class="row-amount">{{ paidMoney(row.amountCents) }}</span><template v-if="can('reconcile')"><el-button link type="primary" :loading="acting === row.orderId" @click="reconcile(row.orderId, 'query')">核对原订单</el-button><el-button v-if="row.status !== 'fulfilled'" link type="primary" :loading="acting === row.orderId" @click="reconcile(row.orderId, 'replay')">重试发放授权</el-button></template></div>
            </template>
            <template v-else-if="tab === 'earnings'">
              <FileTile :name="row.name || ''" :size="42" />
              <div class="row-main"><strong :title="row.name">{{ row.name }}</strong><p>{{ beneficiary(row.beneficiary) }} · {{ row.userId ? `用户 #${row.userId}` : '平台' }} · {{ dateText(row.createdAt) }} · 来源订单 {{ row.orderId }}</p></div>
              <div class="row-side"><span class="row-amount">{{ paidMoney(row.amountCents) }}</span></div>
            </template>
            <template v-else>
              <span class="kind-tile"><WyIcon :d="row.resourceKind === 'share' ? iShare : iKey" /></span>
              <div class="row-main"><div class="row-title"><strong>{{ row.resourceKind === 'share' ? '分享' : '文件' }}授权</strong><el-tag size="small" :type="row.status === 'active' ? 'success' : 'info'">{{ row.status === 'active' ? '有效' : '已撤销' }}</el-tag></div><p>{{ row.buyerUserId ? `买家 #${row.buyerUserId}` : '游客购买' }} · 作者 #{{ row.ownerUserId }} · 资源版本 {{ row.resourceVersion }} · {{ dateText(row.createdAt) }}</p><p>资源 {{ row.resourceRef }} · 订单 {{ row.orderId }}</p><p v-if="row.revokeReason">撤销原因：{{ row.revokeReason }}</p></div>
              <div class="row-side"><el-button v-if="can('revoke') && row.status === 'active'" link type="danger" @click="openRevoke(row.orderId)">撤销访问授权</el-button></div>
            </template>
          </article>
        </div>
        <div v-if="total > 10" class="pagination"><el-select v-model="pageSize" aria-label="每页管理记录" @change="search"><el-option v-for="size in [10,20,50]" :key="size" :value="size" :label="`${size} 条/页`" /></el-select><el-pagination v-model:current-page="page" hide-on-single-page :page-size="pageSize" :total="total" :pager-count="5" layout="prev, pager, next" @current-change="load" /></div>
      </section>
    </template>
    <el-dialog v-model="revokeVisible" title="撤销访问授权" width="min(560px, calc(100vw - 32px))" :close-on-click-modal="false"><el-alert title="撤销会停止这笔订单提供的访问资格，保留历史收款与收益分录；此操作不执行退款。" type="warning" show-icon :closable="false" /><p class="secondary">订单 {{ revokeId }}</p><el-form label-position="top"><el-form-item label="撤销原因"><el-input v-model="reason" type="textarea" :rows="3" maxlength="500" show-word-limit placeholder="请填写至少4个字的原因" /></el-form-item></el-form><el-alert v-if="revokeError" :title="revokeError" type="error" show-icon :closable="false" /><template #footer><el-button :disabled="saving" @click="revokeVisible = false">取消</el-button><el-button type="danger" :loading="saving" @click="revoke">确认撤销授权</el-button></template></el-dialog>
  </div>
</template>
<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue'
import { ElMessage } from 'element-plus'
import FileTile from '@/components/FileTile.vue'
import WyIcon from '@/components/WyIcon.vue'
import { iKey, iRefresh, iShare } from '@/icons/line'
import auth from '@/plugins/auth'
import { getPaidConfig, savePaidConfig, getPaidOrders, getPaidEarnings, getPaidGrants, managePaidOrder, revokePaidGrant, paidMoney, paidMethod, type PaidConfig, type PaidOrder, type PaidEarning, type PaidGrant, type EarningsSummary } from '@/api/pan-paid'
import { formatPanTime } from '@/utils/pan-time'
type ManagementRow = Partial<Omit<PaidOrder, 'status'> & PaidEarning & Omit<PaidGrant, 'status'>> & { status?: string } & { orderId: string; createdAt: string }
const tab = ref('orders'), rows = ref<ManagementRow[]>([]), page = ref(1), pageSize = ref(10), total = ref(0), loading = ref(false), saving = ref(false), error = ref(''), acting = ref(''), configuration = ref<PaidConfig>(), summary = ref<EarningsSummary>(), platformPercent = ref(20), referralPercent = ref(5), minYuan = ref(0.01), maxYuan = ref(10000), revokeVisible = ref(false), revokeId = ref(''), reason = ref(''), revokeError = ref('')
const can = (permission: string) => auth.hasPermi(`pan:paid:${permission}`)
const dateText = (value?: string) => formatPanTime(value)
const beneficiary = (value?: string) => ({ owner: '上传收入', referrer: '推广收入', platform: '平台收入' }[value || ''] || value)
const metrics: { key: keyof EarningsSummary; label: string }[] = [{key:'ownerCents',label:'上传收入'},{key:'referralCents',label:'推广收入'},{key:'platformCents',label:'平台净收入'},{key:'totalCents',label:'分录合计'}]
const message = (failure: unknown) => failure instanceof Error ? failure.message : '操作失败，请重试'
let revision = 0
async function load() { const current = ++revision; loading.value = true; error.value = ''; try { if (tab.value === 'config') { const value = await getPaidConfig(true); if (current === revision) { configuration.value = value; platformPercent.value = value.platformBps / 100; referralPercent.value = value.referralBps / 100; minYuan.value = value.minPriceCents / 100; maxYuan.value = value.maxPriceCents / 100 } } else { const value = tab.value === 'orders' ? await getPaidOrders(page.value, pageSize.value, true) : tab.value === 'earnings' ? await getPaidEarnings(page.value, pageSize.value, true) : await getPaidGrants(page.value, pageSize.value); if (current === revision) { rows.value = value.rows as ManagementRow[]; total.value = Number(value.total); summary.value = value.summary } } } catch (failure) { if (current === revision) error.value = message(failure) } finally { if (current === revision) loading.value = false } }
function search() { page.value = 1; void load() }
function changeTab() { ++revision; rows.value = []; total.value = 0; summary.value = undefined; configuration.value = undefined; search() }
async function saveConfig() { if (saving.value || !configuration.value) return; const value: PaidConfig = { enabled: configuration.value.enabled, platformBps: Math.round(Number(platformPercent.value) * 100), referralBps: Math.round(Number(referralPercent.value) * 100), minPriceCents: Math.round(Number(minYuan.value) * 100), maxPriceCents: Math.round(Number(maxYuan.value) * 100) }; if (![value.platformBps,value.referralBps,value.minPriceCents,value.maxPriceCents].every(Number.isSafeInteger) || value.platformBps < 0 || value.platformBps > 10000 || value.referralBps < 0 || value.referralBps > value.platformBps || value.minPriceCents < 1 || value.maxPriceCents < value.minPriceCents || value.maxPriceCents > 1000000) { error.value = '请检查比例与价格范围：推荐比例不能超过平台比例，最高价格不能低于最低正价格'; return } saving.value = true; try { await savePaidConfig(value); ElMessage.success('收费配置已保存'); await load() } catch (failure) { error.value = message(failure) } finally { saving.value = false } }
async function reconcile(id: string, action: 'query' | 'replay') { if (acting.value) return; acting.value = id; error.value = ''; try { await managePaidOrder(id, action); ElMessage.success(action === 'query' ? '已核对原订单，请查看当前授权状态' : '已重试发放，请查看当前授权状态'); await load() } catch (failure) { error.value = message(failure) } finally { acting.value = '' } }
function openRevoke(id: string) { revokeId.value = id; reason.value = ''; revokeError.value = ''; revokeVisible.value = true }
async function revoke() { const note = reason.value.trim(); if (saving.value) return; if ([...note].length < 4 || [...note].length > 500 || /[\u0000-\u001f\u007f]/.test(note)) { revokeError.value = '原因需4–500字，且不能含控制字符'; return } saving.value = true; try { await revokePaidGrant(revokeId.value, note); revokeVisible.value = false; ElMessage.success('访问授权已撤销'); await load() } catch (failure) { revokeError.value = message(failure) } finally { saving.value = false } }
onMounted(load); onBeforeUnmount(() => { ++revision })
</script>
<style scoped>
.secondary { color: var(--wy-muted); font-size: 13px; line-height: 1.7; }
.row-error { color: var(--wy-warning-ink) !important; }
.row-item .kind-tile { --tile: 42px; }
.el-card .el-alert, .el-dialog .el-alert { margin-bottom: 16px; }
.form-grid { display: grid; grid-template-columns: 1fr 1fr; gap: 0 24px; max-width: 720px; }
.config-form .el-input-number { width: 100%; }
@media (max-width: 650px) { .form-grid { grid-template-columns: 1fr; } }
</style>
