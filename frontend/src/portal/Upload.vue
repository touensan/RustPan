<template>
  <section class="upload-page">
    <header class="upload-heading"><div><h1>{{ onFastHost ? '高速上传' : '上传文件，获取分享链接' }}</h1><p>{{ onFastHost ? '此域名只负责上传流量。完成后由你选择查看文件或返回主站，不会自动跳转。' : '选择或拖入文件，上传完成后可复制链接。' }}</p></div><el-button v-if="!onFastHost && fastAvailable" :loading="fastOpening" @click="openFastUpload"><WyIcon v-if="!fastOpening" :d="iBolt" /><span>进入高速上传</span></el-button></header>
    <div class="upload-layout">
      <main class="upload-main"><GuestUpload :logged-in="props.loggedIn" @upload-identity="emit('upload-identity', $event)" /></main>
      <aside class="upload-aside">
        <section class="upload-side-card"><h2>上传说明</h2>
          <ul>
            <li><i class="kind-tile"><WyIcon :d="iGlobe" /></i><div><strong>访问方式</strong><p>免费存储固定公开展示；付费存储可选择访问范围</p></div></li>
            <li><i class="kind-tile"><WyIcon :d="iKey" /></i><div><strong>提取码</strong><p>支持设置 4–32 位提取码</p></div></li>
            <li><i class="kind-tile"><WyIcon :d="iShield" /></i><div><strong>安全检测</strong><p>文件保存后可访问，检测发现违规会限制访问。检测范围取决于站点设置，见文件详情页。</p></div></li>
          </ul>
        </section>
        <section class="upload-side-card upload-law"><h2>合规要求</h2><p>上传即表示你承诺内容合法合规。请勿上传违法、侵权、泄露隐私或含恶意程序的文件。</p><el-button v-if="site?.contact.contactEnabled" link type="primary" @click="emit('open-contact')">侵权投诉：{{ site.contact.contactTitle || '联系站长' }}</el-button></section>
      </aside>
    </div>
  </section>
</template>
<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import WyIcon from '@/components/WyIcon.vue'
import { iBolt, iGlobe, iKey, iShield } from '@/icons/line'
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
.upload-heading { display: flex; align-items: center; justify-content: space-between; gap: 20px; margin-bottom: 14px; }
.upload-heading > .el-button { flex-shrink: 0; }
.upload-heading p { margin: 2px 0 0; color: var(--wy-muted); font-size: 13.5px; line-height: 1.6; }
.upload-layout { display: grid; grid-template-columns: minmax(0, 1fr) 320px; gap: 16px; align-items: start; }
.upload-main { min-width: 0; }
.upload-aside { position: sticky; top: 16px; display: grid; gap: 14px; }
.upload-side-card { padding: 18px 20px 20px; border-radius: var(--wy-r-lg); background: var(--wy-surface); box-shadow: var(--wy-shadow); }
.upload-side-card p { margin: 1px 0 0; color: var(--wy-muted); font-size: 13px; line-height: 1.7; }
.upload-side-card ul { display: grid; gap: 14px; margin: 14px 0 0; padding: 0; list-style: none; }
.upload-side-card li { display: flex; gap: 12px; }
.upload-side-card li .kind-tile { --tile: 36px; }
.upload-side-card strong { font-size: 13.5px; font-weight: 600; }
.upload-law > p { margin-top: 6px; }
.upload-law .el-button { margin-top: 8px; }
@media (max-width: 960px) {
  .upload-layout { grid-template-columns: minmax(0, 1fr); gap: 12px; }
  .upload-aside { position: static; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px; }
}
@media (max-width: 680px) {
  .upload-heading { flex-direction: column; align-items: flex-start; gap: 10px; margin-bottom: 12px; }
  .upload-aside { grid-template-columns: minmax(0, 1fr); }
  .upload-side-card { padding: 16px; border-radius: 16px; }
  .upload-law { order: -1; }
}
</style>
