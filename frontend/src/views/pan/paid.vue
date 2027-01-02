<template>
  <div class="app-container paid-page">
    <header class="page-heading"><div><h1>购买与收益</h1><p>查看资源购买、上传与推广收入，并维护自己的资源价格。</p></div></header>
    <el-tabs v-model="tab" @tab-change="changeTab"><el-tab-pane label="购买记录" name="orders" /><el-tab-pane label="收入记录" name="earnings" /><el-tab-pane label="我的推广" name="referral" /><el-tab-pane v-if="can('price')" label="资源定价" name="prices" /></el-tabs>
    <el-alert v-if="error" :title="error" type="error" :closable="false" show-icon />
    <section v-if="tab === 'prices'" class="list-card"><PricingPanel /></section>
    <div v-else-if="tab === 'referral'" v-loading="loading" class="referral"><template v-if="referral">
      <section class="list-card"><h2>我的推广码</h2><div class="referral-code"><strong>{{ referral.code }}</strong><el-button @click="copy(referral.code)"><WyIcon :d="iCopy" /><span>复制推广码</span></el-button><el-button v-if="safeReferralUrl" type="primary" @click="copy(safeReferralUrl)"><WyIcon :d="iLink" /><span>复制推广链接</span></el-button></div><p class="secondary">已邀请 {{ referral.invitedCount }} 个账号；推广收益以实际已完成订单的入账记录为准。</p></section>
      <section class="list-card"><h2>我的推荐关系</h2><p v-if="referral.referrerUserId" class="secondary">已绑定推荐人 #{{ referral.referrerUserId }}，该关系保持固定。</p><el-form v-else-if="can('referral')" label-position="top" @submit.prevent="bind"><el-form-item label="推荐人的推广码"><el-input v-model="referralCode" maxlength="64" placeholder="请输入推荐人提供的推广码" /></el-form-item><p class="secondary">仅可绑定一次，不允许推荐自己或形成循环。</p><el-button type="primary" :disabled="!referralCode.trim()" :loading="binding" @click="bind">绑定推荐人</el-button></el-form></section>
    </template></div>
    <template v-else>
      <section v-if="tab === 'earnings' && summary" class="stat-strip" aria-label="收入概况"><div><span>上传收入</span><strong>{{ paidMoney(summary.ownerCents) }}</strong></div><div><span>推广收入</span><strong>{{ paidMoney(summary.referralCents) }}</strong></div><div><span>合计收入</span><strong>{{ paidMoney(summary.totalCents) }}</strong></div></section>
      <section class="list-card">
        <div class="list-tools"><h2>{{ tab === 'orders' ? '购买记录' : '收入记录' }}</h2><span class="tools-note">共 {{ total }} 条</span><div class="tools-end"><button class="icon-btn" type="button" aria-label="刷新" title="刷新" :disabled="loading" @click="load"><WyIcon :d="iRefresh" /></button></div></div>
        <div v-loading="loading" class="row-list">
          <el-empty v-if="!rows.length" :description="error ? '加载失败，请重试' : '暂无记录'" :image-size="72" />
          <article v-for="(row, index) in rows" :key="`${row.orderId}-${index}`" class="row-item is-stack">
            <FileTile :name="row.name || ''" :size="42" />
            <template v-if="tab === 'orders'">
              <div class="row-main"><div class="row-title"><strong :title="row.name">{{ row.name }}</strong><el-tag size="small" :type="row.status === 'fulfilled' ? 'success' : 'warning'">{{ row.status === 'fulfilled' ? row.grantActive ? '授权有效' : '授权已失效' : '待确认' }}</el-tag></div><p :title="row.orderId">{{ paidMethod(row.payType) }} · {{ dateText(row.createdAt) }} · {{ row.orderId }}</p></div>
              <div class="row-side"><span class="row-amount">{{ paidMoney(row.amountCents) }}</span><el-button link type="primary" @click="openOrder(row)">查看订单</el-button><a v-if="row.grantActive && resourceUrl(row.resourceUrl)" :href="resourceUrl(row.resourceUrl)" target="_blank" rel="noopener noreferrer">访问资源</a></div>
            </template>
            <template v-else>
              <div class="row-main"><strong :title="row.name">{{ row.name }}</strong><p>{{ row.beneficiary === 'owner' ? '上传收入' : '推广收入' }} · {{ dateText(row.createdAt) }} · 来源订单 {{ row.orderId }}</p></div>
              <div class="row-side"><span class="row-amount is-in">+{{ paidMoney(row.amountCents) }}</span></div>
            </template>
          </article>
        </div>
        <div v-if="total > 10" class="pagination"><el-select v-model="pageSize" aria-label="每页交易记录" @change="search"><el-option v-for="size in [10,20,50]" :key="size" :value="size" :label="`${size} 条/页`" /></el-select><el-pagination v-model:current-page="page" hide-on-single-page :page-size="pageSize" :total="total" :pager-count="5" layout="prev, pager, next" @current-change="load" /></div>
      </section>
    </template>
    <el-dialog v-model="orderVisible" title="资源购买订单" width="min(620px, calc(100vw - 32px))"><OrderPanel v-if="orderVisible && order" :order-id="order.orderId" :initial="order" @updated="updateOrder" /></el-dialog>
  </div>
</template>
<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { ElMessage } from 'element-plus'
import FileTile from '@/components/FileTile.vue'
import WyIcon from '@/components/WyIcon.vue'
import { iCopy, iLink, iRefresh } from '@/icons/line'
import auth from '@/plugins/auth'
import OrderPanel from '@/components/PanPurchase/OrderPanel.vue'
import PricingPanel from '@/components/PanPurchase/PricingPanel.vue'
import { bindReferral, getPaidEarnings, getPaidOrders, getReferral, paidMoney, paidMethod, resourceUrl, type PaidOrder, type PaidEarning, type ReferralInfo, type EarningsSummary } from '@/api/pan-paid'
import { formatPanTime } from '@/utils/pan-time'
const tab = ref('orders'), rows = ref<(PaidOrder | PaidEarning)[]>([]), total = ref(0), page = ref(1), pageSize = ref(10), loading = ref(false), error = ref(''), summary = ref<EarningsSummary>(), referral = ref<ReferralInfo>(), referralCode = ref(''), binding = ref(false), orderVisible = ref(false), order = ref<PaidOrder>()
const can = (permission: string) => auth.hasPermi(`pan:paid:${permission}`)
const dateText = (value: string) => formatPanTime(value)
const safeReferralUrl = computed(() => { try { if (!referral.value?.url) return ''; const url = new URL(referral.value.url, location.origin); return url.origin === location.origin && !url.username && !url.password ? url.href : '' } catch { return '' } })
const message = (failure: unknown) => failure instanceof Error ? failure.message : '操作失败，请重试'
let revision = 0
async function load() { if (tab.value === 'prices') return; const current = ++revision; loading.value = true; error.value = ''; try { if (tab.value === 'referral') { const result = await getReferral(); if (current === revision) referral.value = result } else { const result = tab.value === 'orders' ? await getPaidOrders(page.value, pageSize.value) : await getPaidEarnings(page.value, pageSize.value); if (current === revision) { rows.value = result.rows; total.value = Number(result.total); summary.value = result.summary } } } catch (failure) { if (current === revision) error.value = message(failure) } finally { if (current === revision) loading.value = false } }
function search() { page.value = 1; void load() }
function changeTab() { ++revision; loading.value = false; rows.value = []; total.value = 0; error.value = ''; search() }
function openOrder(value: PaidOrder) { order.value = value; orderVisible.value = true }
function updateOrder(value: PaidOrder) { order.value = value; const index = rows.value.findIndex(row => row.orderId === value.orderId); if (index >= 0) rows.value[index] = value }
async function copy(value: string) { try { await navigator.clipboard.writeText(value); ElMessage.success('已复制') } catch { ElMessage.error('复制失败，请手动复制') } }
async function bind() { if (binding.value || !referralCode.value.trim()) return; binding.value = true; error.value = ''; try { referral.value = await bindReferral(referralCode.value.trim()); referralCode.value = ''; ElMessage.success('推荐关系已绑定') } catch (failure) { error.value = message(failure) } finally { binding.value = false } }
onMounted(load); onBeforeUnmount(() => { ++revision; referralCode.value = '' })
</script>
<style scoped>
h2 { margin: 0 0 12px; }
.list-tools h2 { margin: 0; }
.secondary { margin: 0; color: var(--wy-muted); font-size: 13px; line-height: 1.7; }
.referral { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: var(--wy-gap); min-height: 140px; }
.referral-code { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin-bottom: 12px; }
.referral-code > strong { flex: 1 0 100%; padding: 12px 16px; border-radius: 12px; background: var(--wy-soft); font-size: 20px; letter-spacing: .02em; overflow-wrap: anywhere; }
.referral-code .el-button { margin: 0; }
.referral .el-form .secondary { margin-bottom: 12px; }
.is-in { color: var(--wy-success-ink); }
@media (max-width: 800px) { .referral { grid-template-columns: minmax(0, 1fr); } }
</style>
