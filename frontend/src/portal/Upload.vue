<template>
  <section class="upload-page">
    <header class="upload-heading"><div><h1>{{ onFastHost ? '高速上传' : '上传文件，获取分享链接' }}</h1><p>{{ onFastHost ? '此域名只负责上传流量。完成后由你选择查看文件或返回主站，不会自动跳转。' : '选择或拖入文件，上传完成后可复制链接。' }}</p></div><el-button v-if="!onFastHost && fastAvailable" type="primary" size="large" :loading="fastOpening" @click="openFastUpload">进入高速上传</el-button></header>
    <el-alert class="upload-law" type="warning" show-icon :closable="false" title="上传即表示你承诺内容合法合规"><p>请勿上传违法、侵权、泄露隐私或含恶意程序的文件。</p></el-alert>
    <div class="upload-layout">
      <main class="upload-main"><GuestUpload :logged-in="props.loggedIn" @upload-identity="emit('upload-identity', $event)" /></main>
      <aside class="upload-aside">
        <section class="upload-side-card"><h2>上传说明</h2><dl><div><dt>访问方式</dt><dd>免费存储固定公开展示；付费存储可选择访问范围</dd></div><div><dt>提取码</dt><dd>支持设置 4–32 位提取码</dd></div><div><dt>安全检测</dt><dd>文件保存后可访问，后台检测发现违规会限制访问</dd></div></dl></section>
        <section class="upload-side-card safety-card"><div class="safety-icon"><el-icon><CircleCheck /></el-icon></div><div><h2>安全审核</h2><p>站长可以启用本地规则、语音转写和模型审核。请在文件详情页查看检测范围。</p></div></section>
        <section v-if="site?.contact.contactEnabled" class="upload-side-card contact-card"><h2>内容投诉</h2><p>如发现侵权内容，请保存文件链接并联系站长处理。</p><el-button link type="primary" @click="emit('open-contact')">{{ site.contact.contactTitle || '联系站长' }}</el-button></section>
      </aside>
    </div>
  </section>
</template>
<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { CircleCheck } from '@element-plus/icons-vue'
import { ElMessage } from 'element-plus'
import GuestUpload from './GuestUpload.vue'
import type { PortalSite } from './api'
import { fastUploadUrl, transferConfig } from '@/utils/pan-transfer'
const props=defineProps<{site?:PortalSite;loggedIn?:boolean}>()
const emit=defineEmits<{(event:'open-contact'):void; (event:'upload-identity',label:string):void}>()
const fastAvailable=ref(false),fastOpening=ref(false)
const uploadOrigin=ref(''),siteOrigin=ref('')
const onFastHost=computed(()=>document.documentElement.dataset.uploadHost === location.hostname)
async function openFastUpload(){
  fastOpening.value=true
  try { location.assign((await fastUploadUrl()).href) }
  catch (error) { ElMessage.warning(error instanceof Error ? error.message : '暂时无法打开高速上传'); fastOpening.value=false }
}
watch(()=>props.site?.site.title,title=>{document.title=`上传文件 - ${title||'白云Rust外链网盘'}`},{immediate:true})
onMounted(async()=>{document.querySelector('meta[name="robots"]')?.setAttribute('content',onFastHost.value?'noindex, nofollow':'index, follow');const config=await transferConfig();uploadOrigin.value=config.uploadBaseUrl;siteOrigin.value=config.siteBaseUrl;fastAvailable.value=!!config.uploadBaseUrl&&config.uploadBaseUrl!==location.origin})
</script>
<style scoped>
.upload-heading{display:flex;align-items:flex-start;justify-content:space-between;gap:16px}.upload-heading>.el-button{flex-shrink:0}
.upload-heading{margin-bottom:16px}.upload-heading h1{font-size:24px;margin:0 0 5px}.upload-heading p{color:var(--portal-muted);font-size:13px;margin:0}.upload-layout{display:grid;grid-template-columns:minmax(0,1.35fr) minmax(280px,.65fr);gap:16px;align-items:start}.upload-main :deep(.guest-card){border-radius:12px;margin:0}.upload-main :deep(.guest-card>.el-card__header){padding:14px 18px}.upload-main :deep(.guest-card>.el-card__body){padding:18px}.upload-main :deep(.guest-upload-zone){min-height:250px;align-content:center;align-items:center;justify-content:center;flex-direction:column;padding:24px;text-align:center}.upload-main :deep(.guest-upload-zone>div:first-child){flex-direction:column;font-size:15px;font-weight:600}.upload-main :deep(.guest-upload-zone>div:first-child .el-icon){font-size:38px}.upload-main :deep(.guest-upload-buttons){width:100%;justify-content:center}.upload-main :deep(.guest-preset){max-width:540px;grid-template-columns:minmax(140px,170px) minmax(210px,320px);justify-content:center}.upload-main :deep(.guest-preset>span){grid-column:1/-1;text-align:center}.upload-aside{display:grid;gap:12px;position:sticky;top:76px}.upload-side-card{background:var(--portal-surface);border:1px solid var(--portal-border);border-radius:12px;padding:18px;box-shadow:0 8px 22px rgba(54,92,135,.06)}.upload-side-card h2{font-size:16px;margin:0 0 12px}.upload-side-card p{font-size:12px;line-height:1.7;color:var(--portal-muted);margin:0}.upload-side-card dl{margin:0;display:grid;gap:12px}.upload-side-card dl div{padding-bottom:10px;border-bottom:1px solid var(--portal-border)}.upload-side-card dl div:last-child{border:0;padding:0}.upload-side-card dt{font-size:12px;font-weight:650;margin-bottom:4px}.upload-side-card dd{font-size:12px;color:var(--portal-muted);margin:0;line-height:1.5}.safety-card{display:flex;gap:12px;background:linear-gradient(145deg,var(--portal-surface),var(--el-fill-color-light))}.safety-icon{width:36px;height:36px;display:grid;place-items:center;flex-shrink:0;border-radius:50%;background:var(--el-color-primary-light-9);color:var(--el-color-primary);font-size:20px}.safety-card h2{margin-bottom:6px}.contact-card .el-button{padding:0;margin-top:8px}
.upload-law{margin-bottom:16px}.upload-law p{margin:5px 0 0;line-height:1.65}
@media(max-width:920px){.upload-layout{grid-template-columns:1fr}.upload-aside{position:static;grid-template-columns:repeat(2,minmax(0,1fr))}.contact-card{grid-column:1/-1}}
@media(max-width:640px){.upload-heading{align-items:center;flex-direction:column}.upload-heading>.el-button{align-self:center}}
@media(max-width:640px){.upload-heading{text-align:center}.upload-heading h1{font-size:22px}.upload-heading p{max-width:34em;margin-inline:auto}.upload-aside{grid-template-columns:1fr}.contact-card{grid-column:auto}.upload-main :deep(.guest-card>.el-card__body){padding:14px}.upload-main :deep(.guest-upload-zone){min-height:0;padding:22px 16px;align-items:center!important}.upload-main :deep(.guest-upload-zone>div:first-child){width:100%;justify-content:center}.upload-main :deep(.guest-upload-buttons){justify-content:center}.upload-main :deep(.guest-preset){grid-template-columns:1fr;width:min(100%,360px);margin-inline:auto}.upload-main :deep(.guest-preset>span){text-align:center}}
</style>
