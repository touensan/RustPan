<template>
  <div class="app-container manage-dashboard" v-loading="loading">
    <header class="page-heading"><h1>管理首页</h1><el-button :loading="loading" @click="load"><WyIcon v-if="!loading" :d="iRefresh" /><span>刷新</span></el-button></header>
    <el-alert v-if="error" :title="error" type="warning" :closable="false" show-icon />
    <section class="panel metrics" aria-label="全站概况">
      <router-link v-for="item in metricCards" :key="item.label" :to="item.to"><i class="kind-tile"><WyIcon :d="item.icon" /></i><span>{{ item.label }}</span><strong>{{ item.value.toLocaleString() }}</strong><small>{{ item.note }}</small></router-link>
    </section>
    <div class="dashboard-grid">
      <section v-if="canFiles" class="panel recent-panel">
        <header><h2>最近文件</h2><el-button link type="primary" @click="router.push('/manage/files')">查看全部<WyIcon :d="iRight" class="more-arrow" /></el-button></header>
        <el-empty v-if="!recentFiles.length" :description="loading ? '正在加载' : '还没有文件'" :image-size="72" />
        <ul v-else>
          <li class="recent-head" aria-hidden="true"><span>文件名称</span><span>上传者</span><span>上传时间</span><span>状态</span></li>
          <li v-for="item in recentFiles" :key="item.fileId">
            <router-link :to="`/manage/files?keyword=${encodeURIComponent(item.name)}`" class="recent-name"><FileTile :name="item.name" :size="40" /><span><strong :title="item.name">{{ item.name }}</strong><small>{{ formatFileSize(item.byteSize) }}</small></span></router-link>
            <span class="recent-owner">{{ item.userId ? item.uploaderName || item.uploaderUserName || `用户 ${item.userId}` : '游客' }}</span>
            <time>{{ item.createdAt ? formatPanTime(item.createdAt, false) : '—' }}</time>
            <el-tag size="small" :type="securityStatusInfo(item.securityStatus).type">{{ securityStatusInfo(item.securityStatus).label }}</el-tag>
          </li>
        </ul>
      </section>
      <nav class="panel quick-panel" aria-label="快捷管理">
        <h2>快捷管理</h2>
        <router-link v-for="item in shortcuts" :key="item.to" :to="item.to"><i class="kind-tile"><WyIcon :d="item.icon" /></i><span><strong>{{ item.label }}</strong><small>{{ item.note }}</small></span><WyIcon :d="iRight" class="go" /></router-link>
      </nav>
    </div>
  </div>
</template>
<script setup lang="ts">
import { computed, onMounted, reactive, ref } from 'vue'
import { useRouter } from 'vue-router'
import WyIcon from '@/components/WyIcon.vue'
import { iAlert, iFiles, iFolder, iReceipt, iRefresh, iRight, iSettings, iShield, iStorage, iTimer, iUsers } from '@/icons/line'
import FileTile from '@/components/FileTile.vue'
import auth from '@/plugins/auth'
import useUserStore from '@/store/modules/user'
import { formatFileSize, getPanFiles, type PanFile } from '@/api/pan'
import { getModerationOverview } from '@/api/pan-moderation'
import { getOperationsUsers } from '@/api/pan-operations'
import { securityStatusInfo } from '@/utils/security-status'
import { formatPanTime } from '@/utils/pan-time'
const user=useUserStore(),router=useRouter(),loading=ref(false),error=ref(''),recentFiles=ref<PanFile[]>([])
const canFiles=computed(()=>auth.hasPermi('pan:manage:file:list')),canUsers=computed(()=>auth.hasPermi('pan:manage:user:list')),canModeration=computed(()=>auth.hasPermi('pan:manage:moderation:list')),canSiteSettings=computed(()=>auth.hasPermi('pan:account:config:view'))
const canManage=computed(()=>user.permissions.includes('*:*:*')||user.permissions.some(value=>value.startsWith('pan:manage:')||value==='pan:billing:manage'))
const metrics=reactive({files:0,users:0,review:0,queue:0})
const metricCards=computed(()=>[
  {label:'全站文件',value:metrics.files,note:'含所有用户',to:'/manage/files',icon:iFiles,show:canFiles.value},
  {label:'注册用户',value:metrics.users,note:'账号总数',to:'/manage/users',icon:iUsers,show:canUsers.value},
  {label:'可能有风险',value:metrics.review,note:'等待人工确认',to:'/manage/moderation',icon:iAlert,show:canModeration.value},
  {label:'检测队列',value:metrics.queue,note:'排队与检测中',to:'/manage/moderation',icon:iTimer,show:canModeration.value},
].filter(item=>item.show))
const shortcuts=computed(()=>[
  {label:'文件管理',note:'维护文件与回收站',to:'/manage/files',icon:iFolder,show:canFiles.value},
  {label:'安全审核',note:'风险文件与申诉',to:'/manage/moderation',icon:iShield,show:canModeration.value},
  {label:'用户管理',note:'账号、分组与余额',to:'/manage/users',icon:iUsers,show:canUsers.value},
  {label:'存储管理',note:'线路、容量与迁移',to:'/manage/storage',icon:iStorage,show:auth.hasPermi('pan:manage:storage:list')},
  {label:'套餐管理',note:'套餐、订单与兑换码',to:'/manage/billing',icon:iReceipt,show:auth.hasPermi('pan:billing:manage')},
  {label:'系统配置',note:'站点、登录与邮件',to:'/system/settings',icon:iSettings,show:canSiteSettings.value},
].filter(item=>item.show))
async function load(){if(!canManage.value){void router.replace('/401');return}loading.value=true;error.value='';const jobs:Promise<void>[]=[];if(canFiles.value)jobs.push(getPanFiles({pageNum:1,pageSize:7,scope:'all'}).then(result=>{metrics.files=Number(result.total);recentFiles.value=result.rows}));if(canUsers.value)jobs.push(getOperationsUsers(1,1,'').then((result:any)=>{metrics.users=Number(result.total||result.data?.total||0)}));if(canModeration.value)jobs.push(getModerationOverview().then(result=>{metrics.review=result.files.filter(item=>item.status==='manual_review').reduce((sum,item)=>sum+Number(item.total),0);metrics.queue=result.queue.filter(item=>['pending','processing'].includes(item.status)).reduce((sum,item)=>sum+Number(item.total),0)}));const results=await Promise.allSettled(jobs);if(results.some(item=>item.status==='rejected'))error.value='部分管理数据暂时无法加载，其余数据已更新';loading.value=false}
onMounted(load)
</script>
<style scoped>
.manage-dashboard { display: grid; gap: var(--wy-gap); }
.manage-dashboard > * { min-width: 0; }
#app .manage-dashboard > header { margin-bottom: 0; }
#app .manage-dashboard > .el-alert { margin: 0; }
.page-heading { display: flex; align-items: center; justify-content: space-between; gap: 18px; }
.panel { min-width: 0; border-radius: var(--wy-r-lg); background: var(--wy-surface); box-shadow: var(--wy-shadow); }
.metrics { display: grid; grid-auto-columns: minmax(0, 1fr); grid-auto-flow: column; padding: 8px; }
.metrics a { position: relative; display: grid; grid-template-columns: auto minmax(0, 1fr); align-items: center; gap: 0 14px; padding: 14px 16px; border-radius: 12px; color: var(--wy-text); transition: background .15s; }
.metrics a:hover { background: var(--wy-soft); }
.metrics a + a::before { content: ''; position: absolute; top: 18px; bottom: 18px; left: -1px; width: 1px; background: var(--wy-line); }
.metrics a:focus-visible, .quick-panel a:focus-visible, .recent-name:focus-visible { outline: 2px solid var(--el-color-primary); outline-offset: -2px; }
.metrics .kind-tile { --tile: 44px; grid-row: 1 / 4; }
.metrics span { color: var(--wy-muted); font-size: 13px; line-height: 18px; }
.metrics strong { font-size: 26px; font-weight: 650; line-height: 34px; letter-spacing: -.01em; }
.metrics small { overflow: hidden; color: var(--wy-muted); font-size: 12px; line-height: 16px; text-overflow: ellipsis; white-space: nowrap; }
.dashboard-grid { display: grid; grid-template-columns: minmax(0, 1fr) 320px; gap: var(--wy-gap); align-items: stretch; }
.recent-panel { padding: 16px 20px 8px; }
.recent-panel > header { display: flex; align-items: center; justify-content: space-between; gap: 12px; margin-bottom: 10px; }
h2 { margin: 0; }
.more-arrow { margin-left: 2px; font-size: 14px; }
.recent-panel ul { margin: 0; padding: 0; list-style: none; }
.recent-panel li { display: grid; grid-template-columns: minmax(0, 1fr) 130px 140px 104px; align-items: center; gap: 16px; min-height: 60px; padding: 0 12px; border-bottom: 1px solid var(--wy-line); color: var(--wy-muted); font-size: 13px; }
.recent-panel li:last-child { border-bottom: 0; }
.recent-panel .recent-head { min-height: 36px; border: 0; border-radius: 10px; background: var(--wy-soft); font-size: 12.5px; }
.recent-panel .el-tag { justify-self: start; }
.recent-name { display: flex; align-items: center; gap: 12px; min-width: 0; border-radius: 10px; color: var(--wy-text); }
.recent-name > span:last-child { min-width: 0; }
.recent-name strong, .recent-name small { display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.recent-name strong { font-size: 14px; font-weight: 600; line-height: 20px; }
.recent-name small { color: var(--wy-muted); font-size: 12px; line-height: 18px; }
.recent-name:hover strong { color: var(--wy-accent-ink); }
.recent-owner { overflow: hidden; color: var(--wy-regular); text-overflow: ellipsis; white-space: nowrap; }
.quick-panel { padding: 16px 10px 10px; }
.quick-panel h2 { padding: 0 10px 8px; }
.quick-panel a { display: flex; align-items: center; gap: 12px; padding: 11px 10px; border-radius: 12px; color: var(--wy-text); transition: background .15s; }
.quick-panel a:hover { background: var(--wy-soft); }
.quick-panel a:hover .kind-tile { background: var(--wy-soft-strong); }
.quick-panel a > span { flex: 1; min-width: 0; }
.quick-panel strong, .quick-panel small { display: block; }
.quick-panel strong { font-size: 14px; font-weight: 600; line-height: 20px; }
.quick-panel small { color: var(--wy-muted); font-size: 12px; line-height: 18px; }
.quick-panel .go { color: var(--el-text-color-placeholder); font-size: 15px; }
@media (max-width: 1180px) {
  .dashboard-grid { grid-template-columns: minmax(0, 1fr); }
  .quick-panel { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .quick-panel h2 { grid-column: 1 / -1; }
}
@media (max-width: 860px) {
  .metrics { grid-auto-flow: row; grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .metrics a:nth-child(odd)::before { display: none; }
  .metrics a:nth-child(n + 3)::after { content: ''; position: absolute; top: 0; right: 14px; left: 14px; height: 1px; background: var(--wy-line); }
}
@media (max-width: 700px) {
  .manage-dashboard { --wy-gap: 12px; }
  .panel { border-radius: 16px; }
  .metrics { padding: 6px; }
  .metrics a { gap: 0 10px; padding: 12px 10px; }
  .metrics .kind-tile { --tile: 36px; }
  .metrics strong { font-size: 22px; line-height: 28px; }
  .recent-panel { padding: 14px 14px 4px; }
  .recent-panel > header { margin-bottom: 2px; }
  .recent-panel .recent-head { display: none; }
  .recent-panel li { grid-template-columns: minmax(0, 1fr) auto; gap: 0 10px; min-height: 0; padding: 12px 0; }
  .recent-owner { display: none; }
  .recent-panel li:not(.recent-head) { position: relative; }
  .recent-panel li time { position: absolute; bottom: 12px; left: 52px; padding-left: 68px; font-size: 12px; line-height: 18px; }
  .recent-panel li .el-tag { grid-column: 2; grid-row: 1; }
  .quick-panel { padding: 14px 6px 8px; }
  .quick-panel a { gap: 10px; padding: 10px 8px; }
  .quick-panel .kind-tile { --tile: 36px; }
  .quick-panel .go { display: none; }
}
@media (max-width: 360px) {
  .recent-panel li .el-tag { grid-row: 2; grid-column: 1; margin: 4px 0 0 52px; }
  .recent-panel li time { bottom: auto; top: 32px; }
}
</style>
