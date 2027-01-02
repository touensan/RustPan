<template>
  <div class="app-container pan-users-page">
    <header class="page-heading"><div><h1>用户管理</h1><p>维护资料、登录安全、余额和用户组；操作自动记录，无需填写理由。</p></div></header>
    <el-alert v-if="error" :title="error" type="error" :closable="false" show-icon />
    <section class="stat-strip" aria-label="当前页概况"><div><span>全部用户</span><strong>{{ total }}</strong></div><div><span>当前页正常</span><strong>{{ activeCount }}</strong></div><div><span>当前页有效 API Key</span><strong>{{ apiCount }}</strong></div></section>
    <section class="list-card has-phone-list" :class="{ 'has-selection': chosenUsers.length }">
      <form class="list-tools" @submit.prevent>
        <el-input v-model="keyword" class="tools-search" placeholder="搜索账号、昵称或邮箱" aria-label="用户检索" clearable maxlength="100" enterkeyhint="search" @keyup.enter="search" @clear="search"><template #prefix><WyIcon :d="iSearch" /></template></el-input>
        <div class="tools-end"><el-button @click="search">搜索</el-button><button class="icon-btn" type="button" aria-label="刷新" title="刷新" :disabled="loading" @click="load"><WyIcon :d="iRefresh" /></button></div>
      </form>
      <div v-if="chosenUsers.length" class="bulk-bar" role="toolbar" aria-label="批量操作"><button class="icon-btn" type="button" aria-label="取消选择" title="取消选择" @click="clearSelection"><WyIcon :d="iClose" /></button><strong>已选择 {{ chosenUsers.length }} 位用户</strong><div><el-button @click="openBatch('0')">批量启用</el-button><el-button type="danger" plain @click="openBatch('1')">批量停用</el-button></div></div>
      <el-table ref="tableRef" v-loading="loading" :data="rows" row-key="userId" class="user-table" @selection-change="selectUsers">
        <el-table-column v-if="auth.hasPermi('pan:manage:user:edit')" type="selection" width="44" :selectable="canBatchEdit" reserve-selection />
        <el-table-column label="用户" min-width="220"><template #default="{ row }"><div class="cell-media"><el-avatar class="identity-avatar" :style="row.avatar ? undefined : avatarStyle(row)" :size="38" :src="row.avatar || undefined">{{ avatarText(row) }}</el-avatar><div class="cell-two"><strong :title="row.nickName || row.userName">{{ row.nickName || row.userName }}</strong><small :title="row.userName">{{ row.userName }} · ID {{ row.userId }}</small></div></div></template></el-table-column>
        <el-table-column label="联系方式" min-width="190"><template #default="{ row }"><div class="cell-two"><span :title="row.email">{{ row.email || '未绑定邮箱' }}</span><small>{{ row.phonenumber || '未绑定手机' }}</small></div></template></el-table-column>
        <el-table-column label="用户组" min-width="110"><template #default="{ row }"><span class="cell-group">{{ row.groupName || '未分组' }}</span></template></el-table-column>
        <el-table-column label="已用空间" width="116"><template #default="{ row }"><span class="number">{{ formatFileSize(row.usedBytes) }}</span></template></el-table-column>
        <el-table-column label="余额" width="110"><template #default="{ row }"><span class="number">¥{{ money(row.balanceCents) }}</span></template></el-table-column>
        <el-table-column label="状态" width="100"><template #default="{ row }"><el-tag size="small" :type="row.status === '0' ? 'success' : 'danger'">{{ row.status === '0' ? '正常' : '已停用' }}</el-tag></template></el-table-column>
        <el-table-column label="操作" width="140" align="right" fixed="right"><template #default="{ row }"><div class="cell-actions"><el-button v-if="canEdit(row)" link type="primary" @click="open(row, 'edit')">管理</el-button><button v-if="canFiles" class="icon-btn" type="button" :aria-label="`查看 ${row.userName} 的文件`" title="用户文件" @click="openFiles(row)"><WyIcon :d="iFolder" /></button><RowMenu :items="moreItems(row)" :label="`${row.userName} 的更多操作`" @select="key => runMore(row, key as 'revoke')" /></div></template></el-table-column>
        <template #empty><el-empty :description="error ? '加载失败，请重试' : '没有符合条件的用户'" :image-size="72" /></template>
      </el-table>
      <div class="phone-list row-list">
        <article v-for="person in rows" :key="person.userId" class="row-item">
          <el-avatar class="identity-avatar" :style="person.avatar ? undefined : avatarStyle(person)" :size="42" :src="person.avatar || undefined">{{ avatarText(person) }}</el-avatar>
          <div class="row-main"><div class="row-title"><strong>{{ person.nickName || person.userName }}</strong><el-tag v-if="person.status !== '0'" size="small" type="danger">停用</el-tag></div><p>{{ person.userName }} · ID {{ person.userId }}<template v-if="isSelf(person)"> · 当前账号</template></p><p>{{ person.groupName || '未分组' }} · {{ formatFileSize(person.usedBytes) }} · ¥{{ money(person.balanceCents) }}</p></div>
          <div class="row-side"><el-button v-if="canEdit(person)" size="small" @click="open(person, 'edit')">管理</el-button><RowMenu :items="phoneItems(person)" :label="`${person.userName} 的更多操作`" @select="key => key === 'files' ? openFiles(person) : runMore(person, key as 'revoke')" /></div>
        </article>
        <el-empty v-if="!rows.length && !loading" :description="error ? '加载失败，请重试' : '没有符合条件的用户'" />
      </div>
      <div v-if="total" class="pagination"><span class="secondary">共 {{ total }} 个用户</span><el-select v-model="pageSize" aria-label="每页用户数量" @change="search"><el-option v-for="size in [10,20,50,100]" :key="size" :value="size" :label="`${size} 条/页`" /></el-select><el-pagination v-model:current-page="page" hide-on-single-page :page-size="pageSize" :total="total" :pager-count="5" layout="prev, pager, next, jumper" @current-change="load" /></div>
    </section>
    <ManagementUserBatch v-model="batchVisible" :users="batchUsers" :status="batchStatus" @saved="batchSaved" />
    <el-dialog v-model="visible" :title="dialogTitle" width="min(680px, calc(100vw - 24px))" :close-on-click-modal="!busy" :close-on-press-escape="!busy" :show-close="!busy">
      <div v-loading="groupsLoading"><p class="dialog-user">{{ target?.nickName || target?.userName }} · {{ target?.userName }} · ID {{ target?.userId }}</p><el-alert v-if="formError" :title="formError" type="error" :closable="false" show-icon /><el-alert v-if="action === 'inspect'" title="在独立窗口打开 5 分钟只读视图，仅可查看文件与下载。当前管理员登录保持不变。" type="info" :closable="false" show-icon /><el-alert v-if="action === 'revoke'" title="撤销后，使用此 Key 的脚本和下载任务会立即失去授权。" type="warning" :closable="false" show-icon />
        <template v-if="action === 'edit'"><el-tabs v-model="editTab"><el-tab-pane label="资料与权限" name="profile"><el-form label-position="top" class="profile-grid"><el-form-item label="头像"><image-upload v-model="form.avatar" :limit="1" :file-size="2" :file-type="['png','jpg','jpeg','webp']" /></el-form-item><div></div><el-form-item label="用户名" required><el-input v-model="form.userName" maxlength="30" /></el-form-item><el-form-item label="昵称" required><el-input v-model="form.nickName" maxlength="30" /></el-form-item><el-form-item label="邮箱"><el-input v-model="form.email" maxlength="191" /></el-form-item><el-form-item label="手机号"><el-input v-model="form.phonenumber" maxlength="20" /></el-form-item><el-form-item label="用户组" required><el-select v-model="form.groupId"><el-option v-for="group in groups" :key="group.groupId" :value="group.groupId" :label="`${group.groupName}${group.enabled ? '' : '（已停用）'}`" :disabled="!group.enabled" /></el-select></el-form-item><el-form-item label="账号状态"><el-radio-group v-model="form.status"><el-radio value="0">正常</el-radio><el-radio value="1" :disabled="!!target && isSelf(target)">停用</el-radio></el-radio-group></el-form-item></el-form><p class="secondary">管理员填写的邮箱会直接作为已验证登录邮箱；当前登录账号不能停用自己。</p></el-tab-pane><el-tab-pane v-if="canBalance" label="存储空间" name="storage"><div v-if="storage" class="storage-overview"><div><span>普通存储</span><strong>{{ formatFileSize(storageClass('temporary').byteSize) }}</strong><small>{{ storageClass('temporary').fileCount }} 个文件</small></div><div><span>会员存储</span><strong>{{ formatFileSize(storageClass('longTerm').byteSize) }}</strong><small>{{ storageClass('longTerm').fileCount }} 个文件</small></div><div><span>当前额度</span><strong>{{ storage.effective.maxStorageBytes ? formatFileSize(storage.effective.maxStorageBytes) : '不限' }}</strong><small>{{ storage.effective.paid ? '付费长期权益' : '免费临时权益' }}</small></div></div><el-alert v-if="migrationTotal" :title="`${migrationTotal} 个文件正在从临时池迁移到长期池；迁移完成前仍显示临时文件，但已受保护按当前存储归属保留。`" type="warning" :closable="false" show-icon /><el-alert v-else-if="storage && !storage.effective.paid && storageClass('longTerm').fileCount" title="该账号没有当前付费权益；现有长期文件属于历史存储归属，继续保留，不代表已购买会员。" type="info" :closable="false" show-icon /><div v-if="storage?.membership" class="membership-line"><span>当前会员</span><strong>{{ storage.membership.planName || `套餐 ${storage.membership.planId}` }}</strong><small>{{ storage.membership.effectiveStatus === 'active' ? `有效至 ${storage.membership.expiresAt || '永久'}` : '当前未生效' }}</small><el-button v-if="storage.membership.effectiveStatus === 'active'" link type="danger" :disabled="busy" @click="cancelMembership">停止会员权益</el-button></div><el-form label-position="top" class="storage-editor"><el-form-item label="授予 / 续期长期空间套餐" required><el-select v-model="storagePlanId" placeholder="选择套餐"><el-option v-for="plan in paidPlans" :key="plan.planId" :value="plan.planId" :label="`${plan.name} · ${((plan.storageBytes || plan.maxStorageBytes) ? formatFileSize(plan.storageBytes || plan.maxStorageBytes) : '不限个人额度')}`" /></el-select></el-form-item><el-form-item label="周期数量"><el-input-number v-model="storageCycles" :min="1" :max="24" :precision="0" /></el-form-item></el-form><p class="secondary">个人免费额度由“资料与权限”的用户组控制；授予长期套餐后，符合条件的普通文件自动迁移，新文件进入会员存储池。管理员操作自动留痕，无需填写理由。</p></el-tab-pane><el-tab-pane label="登录安全" name="security"><el-form label-position="top"><el-form-item label="新密码" required><el-input v-model="newPassword" type="password" show-password maxlength="72" autocomplete="new-password" placeholder="至少 12 个字符" /></el-form-item><p class="secondary">重置后，该用户所有登录会话与 API Key 会立即失效；重置本人密码后需要重新登录。</p></el-form></el-tab-pane><el-tab-pane v-if="canBalance" label="余额" name="balance"><div class="balance-current">当前余额 <strong>¥{{ money(currentBalance) }}</strong></div><el-form label-position="top"><el-form-item label="调整金额（元）" required><el-input-number v-model="balanceYuan" :precision="2" :step="1" :min="-10000" :max="10000" /><span class="secondary">正数充值，负数扣减；每次都会自动写入资金流水。</span></el-form-item></el-form></el-tab-pane></el-tabs></template>
      </div><template #footer><el-button :disabled="busy" @click="visible = false">取消</el-button><el-button :type="action === 'revoke' ? 'danger' : 'primary'" :loading="busy" :disabled="groupsLoading || !canSubmit" @click="submit">{{ submitText }}</el-button></template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, reactive, ref } from 'vue'
import { useRouter } from 'vue-router'
import { ElMessage, ElMessageBox } from 'element-plus'
import WyIcon from '@/components/WyIcon.vue'
import RowMenu, { type RowMenuItem } from '@/components/RowMenu.vue'
import { iClose, iEye, iFolder, iKey, iRefresh, iSearch } from '@/icons/line'
import auth from '@/plugins/auth'
import useUserStore from '@/store/modules/user'
import ManagementUserBatch from '@/components/ManagementUserBatch.vue'
import { formatFileSize } from '@/api/pan'
import { billing, requestKey, type BillingPlan } from '@/api/pan-billing'
import { avatarColor } from '@/utils/avatar'
import { adjustOperationsBalance, createViewSession, getOperationsGroups, getOperationsUsers, getOperationsUserStorage, resetOperationsPassword, revokeOperationsKey, saveOperationsUser, type OperationsUser, type OperationsUserStorage } from '@/api/pan-operations'
const router=useRouter(),operator=useUserStore(),rows=ref<OperationsUser[]>([]),total=ref(0),page=ref(1),pageSize=ref(10),keyword=ref(''),loading=ref(false),error=ref(''),tableRef=ref()
const target=ref<OperationsUser>(),action=ref<'edit'|'revoke'|'inspect'>('edit'),visible=ref(false),busy=ref(false),formError=ref(''),groupsLoading=ref(false),groups=ref<{groupId:number;groupName:string;enabled:boolean}[]>([]),editTab=ref<'profile'|'storage'|'security'|'balance'>('profile'),newPassword=ref(''),balanceYuan=ref(0),currentBalance=ref(0)
const storage=ref<OperationsUserStorage>(),paidPlans=ref<BillingPlan[]>([]),storagePlanId=ref<number>(),storageCycles=ref(1)
const form=reactive({userName:'',nickName:'',avatar:'',email:'',phonenumber:'',status:'0' as '0'|'1',groupId:1})
const canInspect=computed(()=>Number(operator.id)===1&&auth.hasPermi('pan:manage:user:impersonate')),canBalance=computed(()=>auth.hasPermi('pan:billing:adjust')),canFiles=computed(()=>auth.hasPermi('pan:manage:file:list'))
const isSelf=(person:OperationsUser)=>String(person.userId)===String(operator.id)
const canEdit=(person:OperationsUser)=>auth.hasPermi('pan:manage:user:edit')&&(person.userId!==1||isSelf(person))
const canBatchEdit=(person:OperationsUser)=>canEdit(person)&&!isSelf(person)
const moreItems=(person:OperationsUser):RowMenuItem[]=>[...(canInspect.value&&person.userId!==1?[{key:'inspect',label:'只读模拟查看',icon:iEye,disabled:person.status!=='0'}]:[]),...(auth.hasPermi('pan:manage:user:revoke-api')?[{key:'revoke',label:'撤销 API Key',icon:iKey,danger:true,disabled:!person.apiActive}]:[])]
const phoneItems=(person:OperationsUser):RowMenuItem[]=>[...(canFiles.value?[{key:'files',label:'用户文件',icon:iFolder}]:[]),...moreItems(person)]
const avatarText=(person:OperationsUser)=>(person.nickName||person.userName||'?').trim().slice(0,1).toUpperCase()
const avatarStyle=(person:OperationsUser)=>({'--avatar-color':avatarColor(person.userId)} as Record<string,string>)
const activeCount=computed(()=>rows.value.filter(person=>person.status==='0').length),apiCount=computed(()=>rows.value.filter(person=>person.apiActive).length),money=(cents:number)=>((Number(cents)||0)/100).toFixed(2)
const chosenUsers=ref<OperationsUser[]>([]),batchUsers=ref<OperationsUser[]>([]),batchVisible=ref(false),batchStatus=ref<'0'|'1'>('1')
function selectUsers(selection:OperationsUser[]){chosenUsers.value=selection.slice(0,200)}function clearSelection(){tableRef.value?.clearSelection();chosenUsers.value=[]}function openBatch(status:'0'|'1'){batchUsers.value=[...chosenUsers.value];batchStatus.value=status;batchVisible.value=true}async function batchSaved(failedIds:number[]){chosenUsers.value=chosenUsers.value.filter(user=>failedIds.includes(user.userId));await load()}
function runMore(person:OperationsUser,operation:'revoke'|'inspect'){void open(person,operation)}function openFiles(person:OperationsUser){void router.push({path:'/manage/files',query:{userId:String(person.userId),userName:`${person.nickName||person.userName}（${person.userName}）`}})}
const dialogTitle=computed(()=>action.value==='edit'?'管理用户':action.value==='revoke'?'撤销用户 API Key':'只读模拟查看')
const submitText=computed(()=>action.value==='inspect'?'打开只读窗口':action.value==='revoke'?'确认撤销':editTab.value==='storage'?'授予长期空间':editTab.value==='security'?'重置密码':editTab.value==='balance'?'确认调整余额':'保存资料')
const canSubmit=computed(()=>action.value!=='edit'||(editTab.value==='profile'?!!form.userName.trim()&&!!form.nickName.trim()&&!!form.groupId:editTab.value==='storage'?!!storagePlanId.value:editTab.value==='security'?[...newPassword.value].length>=12:Math.round(balanceYuan.value*100)!==0))
const storageClass=(kind:'temporary'|'longTerm')=>storage.value?.files.find(row=>row.storageClass===kind)||{fileCount:0,byteSize:0}
const migrationTotal=computed(()=>storage.value?.migrations.filter(row=>['pending','processing','failed'].includes(row.status)).reduce((sum,row)=>sum+Number(row.total),0)||0)
const message=(failure:unknown)=>failure instanceof Error?failure.message:'操作失败，请重试';let revision=0,formRevision=0
async function load(){const current=++revision;loading.value=true;error.value='';try{const result=await getOperationsUsers(page.value,pageSize.value,keyword.value);if(current===revision){rows.value=result.rows;total.value=Number(result.total);chosenUsers.value=[]}}catch(failure){if(current===revision)error.value=message(failure)}finally{if(current===revision)loading.value=false}}
function search(){page.value=1;void load()}
async function loadStorage(uid:number){const result=await getOperationsUserStorage(uid);storage.value=result;return result}
async function open(person:OperationsUser,operation:typeof action.value){const current=++formRevision;target.value=person;action.value=operation;formError.value='';editTab.value='profile';newPassword.value='';balanceYuan.value=0;storage.value=undefined;storagePlanId.value=undefined;storageCycles.value=1;currentBalance.value=Number(person.balanceCents)||0;Object.assign(form,{userName:person.userName,nickName:person.nickName||person.userName,avatar:person.avatar||'',email:person.email||'',phonenumber:person.phonenumber||'',status:person.status,groupId:Number(person.groupId)});visible.value=true;groupsLoading.value=operation==='edit';if(operation==='edit'){try{const [result,summary,plans]=await Promise.all([getOperationsGroups(),loadStorage(person.userId),canBalance.value?billing<BillingPlan[]>('get','plans',undefined,true):Promise.resolve({data:[]} as {data:BillingPlan[]})]);if(current===formRevision){groups.value=result;paidPlans.value=(plans.data||[]).filter(plan=>!!plan.enabled&&!!plan.isPaid);storagePlanId.value=summary.membership?.planId||paidPlans.value[0]?.planId}}catch(failure){if(current===formRevision)formError.value=message(failure)}finally{if(current===formRevision)groupsLoading.value=false}}}
async function cancelMembership(){if(!target.value||busy.value)return;try{await ElMessageBox.confirm('停止后新上传将按免费临时空间规则处理；已有长期文件不会自动删除或降级。','停止会员权益',{type:'warning'});busy.value=true;await billing('put','memberships',{userId:target.value.userId,action:'cancel'},true);await loadStorage(target.value.userId);ElMessage.success('会员权益已停止')}catch(failure){if(failure!=='cancel'&&failure!=='close')formError.value=message(failure)}finally{busy.value=false}}
async function submit(){if(!target.value||busy.value||!canSubmit.value)return;let preview:Window|null=null;if(action.value==='inspect'){preview=window.open('about:blank','_blank');if(!preview){formError.value='浏览器拦截了只读窗口，请允许弹出窗口后重试';return}}busy.value=true;formError.value='';try{if(action.value==='edit'){if(editTab.value==='profile')await saveOperationsUser(target.value.userId,{...form});else if(editTab.value==='storage'){await billing('put','memberships',{userId:target.value.userId,planId:storagePlanId.value,cycles:storageCycles.value,action:'grant',requestKey:requestKey()},true);await loadStorage(target.value.userId)}else if(editTab.value==='security')await resetOperationsPassword(target.value.userId,newPassword.value);else{const result=await adjustOperationsBalance(target.value.userId,Math.round(balanceYuan.value*100));currentBalance.value=result.balanceCents}}else if(action.value==='revoke')await revokeOperationsKey(target.value.userId);else{const session=await createViewSession(target.value.userId);if(!preview||preview.closed)throw new Error('只读窗口已关闭，请重试');if(!session.readOnly||!/^[a-f0-9]{64}$/.test(session.token)||session.userId!==target.value.userId||session.expiresIn<=0||session.expiresIn>300)throw new Error('只读授权响应无效');preview.sessionStorage.setItem('rustpan.operations.view',JSON.stringify({token:session.token,userId:session.userId,userName:session.userName,expiresAt:Date.now()+session.expiresIn*1000}));preview.opener=null;preview.location.replace(location.origin+'/admin/operations-view')}if(action.value==='inspect'){visible.value=false;ElMessage.success('已打开独立只读窗口')}else{ElMessage.success(editTab.value==='storage'?'长期空间权益已更新，临时文件将自动迁移':editTab.value==='security'?'密码已重置，旧会话已注销':editTab.value==='balance'?'余额已调整并记录流水':'操作已保存');if(action.value!=='edit'||!['balance','storage'].includes(editTab.value))visible.value=false;await load()}}catch(failure){preview?.close();formError.value=message(failure)}finally{busy.value=false}}
onMounted(load);onBeforeUnmount(()=>{++revision;++formRevision})
</script>

<style scoped lang="scss">
.identity-avatar { flex: 0 0 auto; background: var(--avatar-color, #52768b); color: #fff; font-weight: 600; }
.identity-avatar :deep(img) { object-fit: cover; }
.number { font-variant-numeric: tabular-nums; }
.cell-group { display: inline-block; max-width: 100%; padding: 2px 9px; overflow: hidden; border-radius: 7px; background: var(--wy-soft-strong); color: var(--wy-regular); font-size: 12.5px; line-height: 20px; text-overflow: ellipsis; white-space: nowrap; vertical-align: middle; }
.dialog-user { margin-top: 0; font-weight: 600; }
.el-dialog .el-alert { margin-bottom: 16px; }
.profile-grid { display: grid; grid-template-columns: 1fr 1fr; gap: 0 16px; }
.profile-grid :deep(.el-select) { width: 100%; }
.secondary { margin: 0; color: var(--wy-muted); font-size: 13px; line-height: 1.65; }
.balance-current { margin-bottom: 16px; padding: 14px 16px; border-radius: 12px; background: var(--wy-soft); }
.balance-current strong { margin-left: 8px; font-size: 22px; }
.storage-overview { display: grid; grid-template-columns: repeat(3, 1fr); margin-bottom: 14px; padding: 14px 0; border-radius: 12px; background: var(--wy-soft); }
.storage-overview > div { display: grid; gap: 2px; padding: 0 16px; }
.storage-overview > div + div { border-left: 1px solid var(--wy-border); }
.storage-overview span, .storage-overview small, .membership-line span, .membership-line small { color: var(--wy-muted); font-size: 12px; }
.storage-overview strong { font-size: 17px; }
.membership-line { display: grid; grid-template-columns: auto 1fr auto auto; align-items: center; gap: 4px 12px; margin: 12px 0; padding: 12px 16px; border-radius: 12px; background: var(--wy-soft); }
.storage-editor { display: grid; grid-template-columns: 1fr 150px; gap: 12px; }
.storage-editor :deep(.el-select), .storage-editor :deep(.el-input-number) { width: 100%; }
@media (min-width: 701px) { .has-selection > .list-tools { display: none !important; } }
@media (max-width: 700px) {
  .bulk-bar { display: none !important; }
  .profile-grid, .storage-editor { grid-template-columns: 1fr; }
  .profile-grid > div:empty { display: none; }
  .storage-overview > div { padding: 0 10px; }
  .membership-line { grid-template-columns: 1fr auto; }
  .membership-line span, .membership-line small { grid-column: 1 / -1; }
}
</style>
