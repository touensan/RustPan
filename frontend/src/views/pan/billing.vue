<template>
  <div class="app-container billing-page">
    <header class="page-heading"><div><h1>套餐与余额</h1><p>选择存储权益，查询订单与每一笔余额变动。</p></div><button class="icon-btn" type="button" aria-label="刷新" title="刷新" :disabled="loading" @click="load"><WyIcon :d="iRefresh" /></button></header>
    <el-alert v-if="error" :title="error" type="error" :closable="false" show-icon />
    <el-alert v-if="summary?.renewalReminder" :title="summary.renewalReminder.title" :description="`${summary.renewalReminder.message} 到期时间：${summary.renewalReminder.expiresAt}`" :type="summary.renewalReminder.level" :closable="false" show-icon />
    <section v-if="summary" class="overview-card">
      <div class="balance"><span>账户余额</span><strong>{{ money(summary.balanceCents) }}</strong><el-button v-if="canBuy" type="primary" @click="openRecharge">充值余额</el-button></div>
      <div class="membership"><span>当前权益</span><div class="member-name"><strong>{{ summary.effective.name }}</strong><el-tag v-if="summary.effective.paid && summary.membership" size="small" type="success">{{ memberStatus }}</el-tag></div><p v-if="summary.effective.paid && summary.membership">{{ summary.membership.expiresAt ? `${summary.membership.expiresAt} 到期` : '永久有效' }}；已有文件会自动切换为高速文件。</p><p v-else>文件归自己名下，可自行管理。开通会员，文件更高速，下载与预览体验更流畅。</p><ul class="rights-list"><li v-for="right in effectiveRights" :key="right"><WyIcon :d="iCheck" />{{ right }}</li></ul><el-button v-if="canBuy && summary.membership?.effectiveStatus === 'active'" class="cancel-member" link type="danger" @click="cancelMember">取消当前权益</el-button></div>
    </section>
    <el-tabs v-model="tab" @tab-change="loadTab">
      <el-tab-pane label="可选套餐" name="plans"><section v-if="!loading && !plans.length" class="list-card"><el-empty description="暂无开放的套餐" :image-size="72" /></section><div class="plan-grid"><article v-for="plan in plans" :key="plan.planId" class="plan-card"><div class="plan-title"><h2>{{ plan.name }}</h2><el-tag v-if="plan.isPaid" size="small" type="info">付费权益</el-tag></div><p class="plan-summary">{{ planSummary(plan) }}</p><p class="price">{{ money(plan.priceCents) }}<span>/ {{ periodLabel(plan) }}</span></p><el-button v-if="canBuy" type="primary" class="buy-button" @click="openPlan(plan)">{{ plan.priceCents ? `购买 ${plan.name}` : '免费领取' }}</el-button><h3>购买后你将获得</h3><dl class="kv-list"><div v-for="benefit in planBenefits(plan)" :key="benefit.label"><dt>{{ benefit.label }}</dt><dd>{{ benefit.value }}</dd></div></dl><ul class="rights-list"><li v-for="right in planServiceRights(plan)" :key="right"><WyIcon :d="iCheck" />{{ right }}</li></ul><p class="renewal-note">{{ plan.stackable ? '续费后，有效期会从当前到期日继续顺延，不会损失剩余天数。' : '购买后会立即替换当前套餐权益，请确认后再购买。' }}</p></article></div></el-tab-pane>
      <el-tab-pane label="自定义扩展" name="extension"><section class="list-card extension-card"><template v-if="extensionAllowed"><div class="extension-heading"><div><h2>按需增加空间或时长</h2><p class="muted">两项可以分开购买；价格由服务端按当前权益实时计算。</p></div><el-tag type="info">10 GiB / 月 ¥2</el-tag></div><el-radio-group v-model="extensionMode" class="extension-mode" @change="changeExtensionMode"><el-radio-button value="storage">单独加空间</el-radio-button><el-radio-button value="duration">单独续时长</el-radio-button></el-radio-group><div class="extension-form"><el-form-item v-if="extensionMode === 'storage'" label="增加空间"><el-input-number v-model="extraStorageGib" :min="10" :max="500" :step="10" :precision="0" @change="loadExtensionQuote" /><span class="field-hint">GiB，与当前会员同日到期</span></el-form-item><el-form-item v-else label="延长时长"><el-input-number v-model="extraMonths" :min="1" :max="24" :step="1" :precision="0" @change="loadExtensionQuote" /><span class="field-hint">个月，当前总空间保持不变</span></el-form-item></div><div v-loading="extensionLoading" class="extension-quote"><template v-if="extensionQuote"><div><span>当前权益</span><strong>{{ size(extensionQuote.currentStorageBytes) }} · {{ extensionQuote.currentExpiresAt }} 到期</strong></div><div><span>购买后</span><strong>{{ size(extensionQuote.newStorageBytes) }} · {{ extensionQuote.newExpiresAt }} 到期</strong></div><div class="quote-total"><span>本次应付</span><strong>{{ money(extensionQuote.totalCents) }}</strong></div></template></div><p v-if="extensionMode === 'storage' && extensionQuote" class="renewal-note">扩容费用按剩余 {{ extensionQuote.remainingBillingMonths }} 个计费月计算；以后续期会按扩容后的总空间计费。</p><el-form-item label="支付方式"><el-radio-group v-model="extensionPayType"><el-radio value="wallet">账户余额</el-radio><el-radio v-for="kind in summary?.payTypes || []" :key="kind" :value="kind">{{ payLabel(kind) }}</el-radio></el-radio-group></el-form-item><el-button v-if="canBuy" type="primary" :loading="busy" :disabled="!extensionQuote" @click="buyExtension">确认购买扩展</el-button></template><el-alert v-else title="请先购买并激活一个付费会员套餐，再按需单独扩展空间或时长。" type="info" :closable="false" show-icon /></section></el-tab-pane>
      <el-tab-pane label="我的订单" name="orders" class="list-card"><el-table :data="orders" v-loading="tabLoading"><el-table-column label="订单" min-width="250"><template #default="{row}"><div class="cell-two"><strong>{{ row.kind === 'recharge' ? '余额充值' : row.kind === 'extension' ? '自定义扩展' : '套餐购买' }}</strong><small :title="row.orderId">{{ row.orderId }}</small></div></template></el-table-column><el-table-column label="金额" width="110"><template #default="{row}">{{ money(row.amountCents) }}</template></el-table-column><el-table-column label="支付方式" width="110"><template #default="{row}">{{ payLabel(row.payType) }}</template></el-table-column><el-table-column label="状态" width="116"><template #default="{row}"><el-tag size="small" :type="row.status === 'fulfilled' ? 'success' : 'warning'">{{ orderLabel(row.status) }}</el-tag></template></el-table-column><el-table-column prop="createdAt" label="创建时间" width="170" /><el-table-column label="操作" width="85" fixed="right"><template #default="{row}"><el-button link type="primary" @click="showOrder(row.orderId)">详情</el-button></template></el-table-column></el-table><el-pagination v-model:current-page="page" layout="total, prev, pager, next" :total="total" :page-size="10" @current-change="loadTab" /></el-tab-pane>
      <el-tab-pane label="余额流水" name="ledger" class="list-card"><el-table :data="ledger" v-loading="tabLoading"><el-table-column label="变动" width="130"><template #default="{row}"><span :class="row.deltaCents > 0 ? 'positive' : ''">{{ row.deltaCents > 0 ? '+' : '-' }}{{ money(Math.abs(row.deltaCents)) }}</span></template></el-table-column><el-table-column label="余额" width="130"><template #default="{row}">{{ money(row.balanceAfter) }}</template></el-table-column><el-table-column prop="note" label="说明" min-width="190" /><el-table-column prop="sourceRef" label="来源编号" min-width="260" /><el-table-column prop="createdAt" label="时间" width="170" /></el-table><el-pagination v-model:current-page="page" layout="total, prev, pager, next" :total="total" :page-size="10" @current-change="loadTab" /></el-tab-pane>
      <el-tab-pane label="兑换权益" name="redeem"><section class="list-card redeem-card"><h2>使用兑换码</h2><p class="muted">兑换成功后，余额或套餐会立即加入此账户。同一兑换码是否可再次使用，以发行规则为准。</p><el-form label-position="top" @submit.prevent="redeem"><el-form-item label="兑换码"><el-input v-model="code" placeholder="输入兑换码" maxlength="64" autocomplete="off" /></el-form-item><el-button v-if="canBuy" type="primary" native-type="submit" :loading="busy" :disabled="!code.trim()">确认兑换</el-button></el-form></section></el-tab-pane>
    </el-tabs>
    <el-dialog v-model="checkoutDialog" :title="selected ? '确认购买套餐' : '充值余额'" width="540px" class="billing-dialog" :close-on-click-modal="false">
      <el-form label-position="top"><template v-if="selected"><h2>{{ selected.name }}</h2><p class="muted">{{ planSummary(selected) }}</p><div class="checkout-benefits"><span v-for="benefit in planBenefits(selected)" :key="benefit.label"><strong>{{ benefit.value }}</strong>{{ benefit.label }}</span></div><el-form-item label="购买周期数量"><el-input-number v-model="cycles" :min="1" :max="selected.periodUnit === 'permanent' ? 1 : 24" :precision="0" /><span class="field-hint">每周期 {{ periodLabel(selected) }}</span></el-form-item><el-alert :title="selected.stackable ? '续费从当前到期日继续顺延；改买其他等级时，以新套餐权益为准。' : '此套餐将替换当前权益。'" type="info" :closable="false" /></template><el-form-item v-else label="充值金额（元，1–10000）"><el-input-number v-model="rechargeYuan" :min="1" :max="10000" :precision="2" /></el-form-item><p class="total">应付 {{ money(totalCents) }}</p><el-form-item v-if="totalCents > 0" label="支付方式"><el-radio-group v-model="payType"><el-radio v-if="selected" value="wallet">账户余额</el-radio><el-radio v-for="kind in summary?.payTypes || []" :key="kind" :value="kind">{{ payLabel(kind) }}</el-radio></el-radio-group><p v-if="!selected && !summary?.payTypes.length" class="muted">在线支付暂未开放，请稍后再试。</p></el-form-item></el-form>
      <template #footer><el-button @click="checkoutDialog = false">取消</el-button><el-button type="primary" :loading="busy" :disabled="totalCents > 0 && !payType" @click="checkout">{{ totalCents === 0 ? '确认领取' : '确认下单' }}</el-button></template>
    </el-dialog>
    <el-dialog v-model="orderDialog" title="订单详情" width="600px" class="billing-dialog" :close-on-click-modal="false"><template v-if="currentOrder"><el-alert :title="currentOrder.status === 'fulfilled' ? '订单已完成，余额或权益已发放' : currentOrder.gatewayStatus === 'paid' ? '已确认收款，权益正在发放，可安全核对原订单' : '等待付款或支付确认，请勿重复购买'" :type="currentOrder.status === 'fulfilled' ? 'success' : 'info'" :closable="false" /><el-descriptions :column="1" border class="order-details"><el-descriptions-item label="订单号"><span class="wrap">{{ currentOrder.orderId }}</span></el-descriptions-item><el-descriptions-item label="商品">{{ currentOrder.snapshot?.name || '余额充值' }}</el-descriptions-item><el-descriptions-item label="金额">{{ money(currentOrder.amountCents) }}</el-descriptions-item><el-descriptions-item label="状态">{{ orderLabel(currentOrder.status) }}</el-descriptions-item><el-descriptions-item label="支付方式">{{ payLabel(currentOrder.payType) }}</el-descriptions-item></el-descriptions><p v-if="currentOrder.lastError" class="muted">{{ currentOrder.lastError }}</p><template v-if="currentOrder.payInfo && currentOrder.status !== 'fulfilled'"><a v-if="paymentUrl" :href="paymentUrl" target="_blank" rel="noopener noreferrer" class="payment-link">打开支付页面</a><el-input v-else type="textarea" :model-value="currentOrder.payInfo" readonly :rows="3" aria-label="支付信息" /></template></template><template #footer><el-button @click="orderDialog = false">关闭</el-button><el-button v-if="currentOrder?.status !== 'fulfilled' && canBuy" type="primary" :loading="busy" @click="queryOrder">核对原订单</el-button></template></el-dialog>
  </div>
</template>
<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import WyIcon from '@/components/WyIcon.vue'
import { iCheck, iRefresh } from '@/icons/line'
import { useRoute } from 'vue-router'
import { ElMessage, ElMessageBox } from 'element-plus'
import auth from '@/plugins/auth'
import { billing, requestKey, money, payLabel, orderLabel, periodLabel, type BillingPlan, type BillingOrder, type BillingSummary, type ExtensionQuote, type Ledger } from '@/api/pan-billing'
const summary=ref<BillingSummary|null>(null), plans=ref<BillingPlan[]>([]), orders=ref<BillingOrder[]>([]), ledger=ref<Ledger[]>([]), loading=ref(false), tabLoading=ref(false), busy=ref(false), error=ref(''), tab=ref('plans'), page=ref(1), total=ref(0), code=ref('')
const checkoutDialog=ref(false), selected=ref<BillingPlan|null>(null), cycles=ref(1), rechargeYuan=ref(10), payType=ref(''), pendingKey=ref(''), redeemKey=ref(''), orderDialog=ref(false), currentOrder=ref<BillingOrder|null>(null)
const extensionMode=ref<'storage'|'duration'>('storage'), extraStorageGib=ref(10), extraMonths=ref(1), extensionQuote=ref<ExtensionQuote|null>(null), extensionLoading=ref(false), extensionPayType=ref('wallet'), extensionKey=ref('')
const canBuy=computed(()=>auth.hasPermi('pan:billing:buy')), totalCents=computed(()=>selected.value ? selected.value.priceCents*cycles.value : Math.round(rechargeYuan.value*100)), memberStatus=computed(()=>({active:'生效中',expired:'已到期',cancelled:'已取消'}[summary.value?.membership?.effectiveStatus || ''] || '未生效'))
const extensionAllowed=computed(()=>Boolean(summary.value?.effective.paid&&summary.value?.membership?.effectiveStatus==='active'&&summary.value?.membership?.expiresAt))
function rights(value:Partial<BillingPlan> & Partial<BillingSummary['effective']>){const fileLimit=Number(value.uploadSize)||Number(value.maxFileBytes)||0,storage=Number(value.storageBytes)||Number(value.maxStorageBytes)||0,active=Number(value.maxActiveUploads)||1,pool=String(value.storagePool||'free_local'),shared=['free_local','quark_free','quark_r2_migrated'].includes(pool);return [value.allowUpload===false||Number(value.allowUpload)===0?'不可上传':`可上传；单文件最大 ${fileLimit?size(fileLimit):'不限'}`,shared?`个人使用额度 ${storage?size(storage):'10.00 GiB'}`:storage?`个人空间 ${size(storage)}`:'个人空间不限',value.allowPreview===false||Number(value.allowPreview)===0?'不含在线预览':'支持在线预览',value.allowDelete===false||Number(value.allowDelete)===0?'不允许自行删除':'文件归自己名下，可自行管理和删除',value.allowApi===false||Number(value.allowApi)===0?'不含开放 API':'可使用开放 API',`最多 ${active} 个上传任务同时进行`,shared?'普通文件，支持日常分享与下载':'高速文件，传输更快速，使用体验更流畅',Number(value.overageCentsPerGib)>0?`超额空间 ¥${(Number(value.overageCentsPerGib)/100).toFixed(2)}/GiB`:'不收取超额空间费']}
const effectiveRights=computed(()=>summary.value?rights(summary.value.effective):[])
function planLimits(plan:BillingPlan){return{file:Number(plan.uploadSize)||Number(plan.maxFileBytes)||0,storage:Number(plan.storageBytes)||Number(plan.maxStorageBytes)||0,active:Number(plan.maxActiveUploads)||1,paid:Boolean(plan.isPaid)&&String(plan.storagePool||'free_local')!=='free_local'}}
function planSummary(plan:BillingPlan){const {storage,paid}=planLimits(plan);return paid?`${storage?size(storage):'不限容量'}个人专属空间，文件更高速，畅享流畅体验。`:`${storage?size(storage):'10.00 GiB'}个人额度，适合日常分享。`}
function planBenefits(plan:BillingPlan){const {file,storage,active}=planLimits(plan),preview=plan.allowPreview!==false&&Number(plan.allowPreview)!==0,api=plan.allowApi!==false&&Number(plan.allowApi)!==0;return[{label:'个人专属空间',value:storage?size(storage):'不限容量'},{label:'单文件上传',value:file?`最大 ${size(file)}`:'不限大小'},{label:'并发上传任务',value:`最多 ${active} 个`},{label:'内容使用能力',value:preview&&api?'在线预览 + API':preview?'在线预览':api?'开放 API':'基础下载'}]}
function planServiceRights(plan:BillingPlan){const paid=planLimits(plan).paid,manage=plan.allowDelete!==false&&Number(plan.allowDelete)!==0;return[paid?'高速文件，下载与预览更流畅':'普通文件，便捷分享与下载',manage?'文件归你本人，可随时管理和删除':'不支持自行删除',Number(plan.overageCentsPerGib)>0?`超出套餐空间后按 ¥${(Number(plan.overageCentsPerGib)/100).toFixed(2)}/GiB 计费`:'套餐内不收取额外空间费']}
const paymentUrl=computed(()=>{try{const u=new URL(currentOrder.value?.payInfo || '');return u.protocol==='https:' && !u.username && !u.password ? u.href : ''}catch{return ''}})
const message=(e:unknown)=>e instanceof Error?e.message:'操作失败，请稍后重试',size=(n:number)=>`${(n/1024**3).toFixed(2)} GiB`
async function load(){loading.value=true;error.value='';try{const [s,p]=await Promise.all([billing<BillingSummary>('get','summary'),billing<BillingPlan[]>('get','plans')]);summary.value=s.data;plans.value=p.data;await loadTab()}catch(e){error.value=message(e)}finally{loading.value=false}}
async function loadTab(){if(tab.value==='extension'){await loadExtensionQuote();return}if(!['orders','ledger'].includes(tab.value))return;tabLoading.value=true;try{if(tab.value==='orders'){const r=await billing<BillingOrder>('get','orders',undefined,false,{pageNum:page.value,pageSize:10});orders.value=r.rows;total.value=r.total}else{const r=await billing<Ledger>('get','ledger',undefined,false,{pageNum:page.value,pageSize:10});ledger.value=r.rows;total.value=r.total}}catch(e){error.value=message(e)}finally{tabLoading.value=false}}
function extensionParams(){return extensionMode.value==='storage'?{storageGib:extraStorageGib.value,months:0}:{storageGib:0,months:extraMonths.value}}
function changeExtensionMode(){extensionQuote.value=null;extensionKey.value='';void loadExtensionQuote()}
async function loadExtensionQuote(){if(!extensionAllowed.value){extensionQuote.value=null;return}extensionLoading.value=true;try{extensionQuote.value=(await billing<ExtensionQuote>('get','extension/quote',undefined,false,extensionParams())).data}catch(e){extensionQuote.value=null;ElMessage.error(message(e))}finally{extensionLoading.value=false}}
async function buyExtension(){if(!extensionQuote.value||busy.value)return;try{await ElMessageBox.confirm(`${extensionQuote.value.name}，应付 ${money(extensionQuote.value.totalCents)}。确认下单？`,'确认购买自定义扩展',{type:'info',confirmButtonText:'确认购买'});if(!extensionKey.value)extensionKey.value=requestKey();busy.value=true;const r=await billing<BillingOrder>('post','orders',{kind:'extension',...extensionParams(),cycles:1,payType:extensionPayType.value,maxAmountCents:extensionQuote.value.totalCents,requestKey:extensionKey.value});currentOrder.value=r.data;orderDialog.value=true;extensionKey.value='';await load();await loadExtensionQuote()}catch(e){if(e!=='cancel'&&e!=='close')ElMessage.error(message(e))}finally{busy.value=false}}
function openPlan(plan:BillingPlan){selected.value=plan;cycles.value=1;payType.value='wallet';pendingKey.value=requestKey();checkoutDialog.value=true}
function openRecharge(){selected.value=null;payType.value=summary.value?.payTypes[0]||'';pendingKey.value=requestKey();checkoutDialog.value=true}
async function checkout(){busy.value=true;try{const r=await billing<BillingOrder>('post','orders',{kind:selected.value?'plan':'recharge',planId:selected.value?.planId,cycles:cycles.value,amountCents:selected.value?undefined:totalCents.value,payType:payType.value||'wallet',maxAmountCents:totalCents.value,requestKey:pendingKey.value});currentOrder.value=r.data;checkoutDialog.value=false;orderDialog.value=true;await load()}catch(e){ElMessage.error(message(e))}finally{busy.value=false}}
async function showOrder(id:string){try{currentOrder.value=(await billing<BillingOrder>('get',`orders/${id}`)).data;orderDialog.value=true}catch(e){ElMessage.error(message(e))}}
async function queryOrder(){if(!currentOrder.value)return;busy.value=true;try{currentOrder.value=(await billing<BillingOrder>('post',`orders/${currentOrder.value.orderId}/query`)).data;await load()}catch(e){ElMessage.error(message(e))}finally{busy.value=false}}
async function redeem(){if(!code.value.trim()||busy.value)return;if(!redeemKey.value)redeemKey.value=requestKey();busy.value=true;try{currentOrder.value=(await billing<BillingOrder>('post','redeem',{code:code.value.trim(),claimKey:redeemKey.value})).data;code.value='';redeemKey.value='';orderDialog.value=true;await load();ElMessage.success('兑换成功')}catch(e){ElMessage.error(message(e))}finally{busy.value=false}}
async function cancelMember(){try{await ElMessageBox.confirm('取消后当前套餐权益立即停止，已支付金额不会自动退款。确认取消？','取消当前权益',{type:'warning',confirmButtonText:'确认取消权益'});await billing('post','membership/cancel');await load()}catch(e){if(e!=='cancel'&&e!=='close')ElMessage.error(message(e))}}
const route=useRoute()
onMounted(async()=>{await load();const id=String(route.query.orderId||'');if(/^[a-f0-9]{32}$/.test(id))await showOrder(id)})
</script>
<style scoped>
.page-heading { display: flex; align-items: center; justify-content: space-between; gap: 16px; }
.muted { color: var(--wy-muted); font-size: 13px; line-height: 1.7; }
.positive { color: var(--wy-success-ink); }

/* 余额与当前权益放在同一张卡 */
.overview-card { display: grid; grid-template-columns: minmax(230px, .8fr) minmax(0, 2fr); margin-bottom: var(--wy-gap); padding: 20px 0; border-radius: var(--wy-r-lg); background: var(--wy-surface); box-shadow: var(--wy-shadow); }
.overview-card > div { min-width: 0; padding: 0 24px; }
.overview-card > div + div { border-left: 1px solid var(--wy-line); }
.overview-card > div > span { display: block; color: var(--wy-muted); font-size: 13px; line-height: 20px; }
.balance { display: flex; flex-direction: column; align-items: flex-start; }
.balance strong { margin: 2px 0 16px; font-size: 32px; font-weight: 650; line-height: 42px; letter-spacing: -.02em; font-variant-numeric: tabular-nums; }
.balance .el-button { margin-top: auto; }
.member-name { display: flex; align-items: center; gap: 10px; margin-top: 2px; }
.member-name strong { font-size: 20px; font-weight: 650; line-height: 32px; }
.membership p { margin: 2px 0 0; color: var(--wy-muted); font-size: 13px; line-height: 1.7; }
.membership .rights-list { grid-template-columns: repeat(2, minmax(0, 1fr)); margin-top: 12px; }
.cancel-member { margin: 12px 0 0; }
.rights-list { display: grid; gap: 8px 20px; margin: 0; padding: 0; color: var(--wy-regular); font-size: 13.5px; line-height: 20px; list-style: none; }
.rights-list li { display: flex; gap: 8px; min-width: 0; }
.rights-list .wy-icon { margin-top: 2px; color: var(--wy-action); font-size: 16px; }

/* 套餐 */
.plan-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(270px, 1fr)); gap: var(--wy-gap); }
.plan-card { max-width: 560px; display: flex; flex-direction: column; padding: 22px; border-radius: var(--wy-r-lg); background: var(--wy-surface); box-shadow: var(--wy-shadow); }
.plan-title { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
.plan-title h2 { margin: 0; font-size: 16px; }
.plan-summary { min-height: 42px; margin: 6px 0 0; color: var(--wy-muted); font-size: 13px; line-height: 21px; }
.price { margin: 12px 0 16px; font-size: 32px; font-weight: 650; line-height: 40px; letter-spacing: -.02em; font-variant-numeric: tabular-nums; }
.price span { margin-left: 6px; color: var(--wy-muted); font-size: 13px; font-weight: 400; letter-spacing: 0; }
.buy-button { width: 100%; height: 40px !important; }
.plan-card h3 { margin: 20px 0 2px; font-size: 13px; font-weight: 600; }
.plan-card .kv-list > div { padding: 9px 0; }
.plan-card .rights-list { padding-top: 12px; border-top: 1px solid var(--wy-line); }
.renewal-note { margin: 14px 0 0; color: var(--wy-muted); font-size: 12.5px; line-height: 1.65; }

/* 扩展与兑换 */
.extension-card, .redeem-card { max-width: 760px; padding: 20px 22px 22px !important; }
.extension-heading { display: flex; align-items: flex-start; justify-content: space-between; gap: 12px; }
.extension-heading p, .redeem-card p { margin: 2px 0 0; }
.extension-card h2, .redeem-card h2 { margin: 0; }
.redeem-card .el-form { margin-top: 16px; }
.extension-mode { margin: 16px 0; }
.extension-form { max-width: 480px; }
.extension-quote { display: grid; grid-template-columns: 1fr 1fr 150px; min-height: 66px; margin: 4px 0 14px; padding: 14px 0; border-radius: 12px; background: var(--wy-soft); }
.extension-quote > div { display: flex; min-width: 0; flex-direction: column; gap: 3px; padding: 0 16px; }
.extension-quote > div + div { border-left: 1px solid var(--wy-border); }
.extension-quote span { color: var(--wy-muted); font-size: 12.5px; }
.extension-quote strong { font-size: 13.5px; font-weight: 600; line-height: 1.5; }
.extension-quote .quote-total strong { font-size: 21px; line-height: 1.3; }

/* 下单弹窗 */
.checkout-benefits { display: grid; grid-template-columns: 1fr 1fr; gap: 12px 16px; margin: 12px 0 18px; padding: 14px 16px; border-radius: 12px; background: var(--wy-soft); }
.checkout-benefits span { display: flex; flex-direction: column; color: var(--wy-muted); font-size: 12.5px; }
.checkout-benefits strong { color: var(--wy-text); font-size: 14px; }
.field-hint { margin-left: 12px; color: var(--wy-muted); font-size: 13px; }
.total { font-size: 22px; font-weight: 600; }
.order-details { margin: 18px 0; }
.wrap { overflow-wrap: anywhere; }
.payment-link { display: inline-block; padding: 9px 20px; border-radius: 10px; background: var(--wy-ink); color: var(--wy-on-ink); font-weight: 600; }
.el-pagination { flex-wrap: wrap; justify-content: flex-end; margin-top: 12px; }
.billing-page :deep(.billing-dialog) { max-width: calc(100vw - 24px); }
@media (max-width: 760px) {
  .overview-card { grid-template-columns: minmax(0, 1fr); padding: 4px 0; border-radius: 16px; }
  .overview-card > div { padding: 14px 16px; }
  .overview-card > div + div { border-top: 1px solid var(--wy-line); border-left: 0; }
  .balance { display: grid; grid-template-columns: 1fr auto; align-items: center; }
  .balance strong { grid-row: 2; margin: 0; font-size: 27px; line-height: 36px; }
  .balance .el-button { grid-row: 1 / 3; grid-column: 2; margin: 0; }
  .membership .rights-list { grid-template-columns: minmax(0, 1fr); }
  .plan-card { padding: 18px 16px; border-radius: 16px; }
  .plan-summary { min-height: 0; }
  .extension-heading { flex-direction: column; }
  .extension-quote { grid-template-columns: 1fr; gap: 10px; }
  .extension-quote > div + div { border-left: 0; }
  .field-hint { display: block; margin: 8px 0 0; }
  .el-pagination { justify-content: center; }
}
</style>
