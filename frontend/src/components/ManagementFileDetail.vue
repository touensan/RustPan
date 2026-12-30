<template>
  <el-dialog v-model="visible" class="management-file-dialog" :title="file ? `文件详情 · ${file.name}` : '文件详情'" width="min(920px, calc(100vw - 28px))" align-center append-to-body destroy-on-close @closed="resetPreview">
    <div v-if="file" class="file-detail">
      <section class="facts">
        <div><span>文件编号</span><strong>{{ file.fileId }}</strong></div><div><span>所属用户</span><strong>{{ file.userId ?? '游客' }}</strong></div>
        <div><span>文件大小</span><strong>{{ formatFileSize(file.byteSize) }}</strong></div><div><span>文件类型</span><strong>{{ (file.extension || '未知').toUpperCase() }}</strong></div>
        <div><span>对外访问</span><strong>{{ externalAccessText }}</strong></div><div><span>上传时间</span><strong>{{ formatPanTime(file.createdAt) }}</strong></div>
      </section>

      <section v-if="canReview" class="preview-panel">
        <header><div><h3>管理员审查预览</h3><p>打开详情后自动加载安全的限量预览。这是独立的管理审查权限，不会向上传者或访客开放待检测、受限文件。</p></div></header>
        <el-alert v-if="previewError" :title="previewError" type="warning" :closable="false" show-icon />
        <div v-if="kind === 'text' && textLoaded" class="text-preview">
          <el-alert v-if="textBinary" title="检测到二进制内容，已停止文本渲染" description="文件扩展名与实际内容不符。为避免页面卡死，请使用“下载审查副本”在本地检查。" type="warning" :closable="false" show-icon />
          <template v-else><p v-if="textTruncated">仅显示文件开头 128 KiB，完整内容请下载审查副本。</p><MarkdownPreview v-if="file.extension.toLowerCase() === 'md'" :text="textPreview" /><pre v-else>{{ textPreview }}</pre></template>
        </div>
        <div v-else-if="previewUrl" class="preview-stage">
          <img v-if="kind === 'image'" :src="previewUrl" :alt="file.name" @error="previewFailed" />
          <video v-else-if="kind === 'video'" :src="previewUrl" controls preload="metadata" playsinline @error="previewFailed" />
          <audio v-else-if="kind === 'audio'" :src="previewUrl" controls preload="metadata" @error="previewFailed" />
          <iframe v-else-if="kind === 'document'" :src="previewUrl" :title="`管理员预览 ${file.name}`" referrerpolicy="no-referrer" />
        </div>
        <p v-else-if="previewLoading" class="preview-authorizing" role="status" aria-live="polite"><span aria-hidden="true" />正在打开审查预览…</p>
        <el-empty v-else-if="!previewable" description="该格式暂不支持浏览器内直接预览，可下载审查副本" :image-size="72" />
      </section>

      <section class="security-panel"><h3>检测结论</h3><SecuritySummary v-if="file.securitySummary" :summary="file.securitySummary" :file-type="file.extension" :queue-ahead="file.queueAhead ?? file.queue_ahead" :eta-seconds="file.etaSeconds ?? file.eta_seconds" /><el-alert v-else-if="queueProgress" :title="queueProgress" type="info" :closable="false" show-icon /><el-alert v-else title="暂未生成检测摘要，可查看下方记录或重新检测" type="warning" :closable="false" show-icon /></section>
      <section v-if="canReadScans" class="scan-panel"><div class="section-title"><h3>检测记录</h3><el-button link type="primary" :loading="scanLoading" @click="loadScans">刷新记录</el-button></div><el-alert v-if="scanError" :title="scanError" type="warning" :closable="false" /><el-empty v-else-if="!scanLoading && !scans.length" description="暂无检测记录" :image-size="60" /><ol v-else class="timeline"><li v-for="scan in scans" :key="scan.scanId"><div><el-tag size="small" :type="tagType(scan.status)">{{ statusText(scan.status) }}</el-tag><strong>{{ sourceText(scan.source) }}{{ scan.provider ? ` · ${scan.provider}` : '' }}</strong><time>{{ formatPanTime(scan.createdAt) }}</time></div><p>{{ moderationDescription(scan.description || scan.reason) }}</p><details v-if="scan.evidenceTimeline?.length"><summary>查看证据摘要</summary><p v-for="item in scan.evidenceTimeline" :key="`${scan.scanId}-${item.order}`">{{ item.order }}. {{ item.summary }}</p></details></li></ol></section>
    </div>
    <template #footer><div class="dialog-actions"><el-button v-if="canReview" :loading="downloadBusy" @click="download">下载审查副本</el-button><el-button v-if="canReview" type="success" @click="emitReview('approve')">{{ file?.securityStatus === 'blocked' ? '解封 / 人工通过' : '人工通过' }}</el-button><el-button v-if="canReview" type="warning" @click="emitReview('rescan')">重新检测</el-button><el-button v-if="canReview" type="danger" @click="emitReview('block')">封禁文件</el-button><el-button @click="visible=false">关闭</el-button></div></template>
  </el-dialog>
</template>

<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import auth from '@/plugins/auth'
import { ElMessage } from 'element-plus'
import type { PanFile } from '@/api/pan'
import { formatFileSize } from '@/api/pan'
import { downloadReview, errorMessage, getReviewText, getReviewUrl, getScans, type FileReviewAction, type Scan } from '@/api/pan-moderation'
import { formatPanTime } from '@/utils/pan-time'
import { moderationDescription, moderationQueueText, securityStatusInfo } from '@/utils/security-status'
import MarkdownPreview from '@/components/MarkdownPreview.vue'
import SecuritySummary from '@/components/SecuritySummary.vue'

const visible = defineModel<boolean>({ required: true })
const props = defineProps<{ file: PanFile | null; management?: boolean }>()
const canReview = computed(() => props.management === true && auth.hasPermi('pan:manage:moderation:review'))
const canReadScans = computed(() => props.management === true && auth.hasPermi('pan:manage:moderation:list'))
const emit = defineEmits<{ review: [file: PanFile, action: FileReviewAction] }>()
const previewUrl = ref(''), previewLoading = ref(false), previewError = ref(''), downloadBusy = ref(false)
const textPreview = ref(''), textLoaded = ref(false), textTruncated = ref(false), textBinary = ref(false)
const scans = ref<Scan[]>([]), scanLoading = ref(false), scanError = ref('')
const images = ['jpg','jpeg','png','gif','webp','avif','bmp','svg']
const videos = ['mp4','webm','mov','m4v','ogv']
const audios = ['mp3','wav','flac','m4a','aac','ogg','oga','opus']
const documents = ['pdf','txt','md','json','xml','csv','log']
const textDocuments = ['txt','md','json','xml','csv','log']
const kind = computed(() => { const ext = props.file?.extension?.toLowerCase() || ''; return images.includes(ext) ? 'image' : videos.includes(ext) ? 'video' : audios.includes(ext) ? 'audio' : textDocuments.includes(ext) ? 'text' : 'document' })
const previewable = computed(() => { const ext=props.file?.extension?.toLowerCase() || ''; return [...images,...videos,...audios,...documents].includes(ext) })
const externalAccessText = computed(() => ({public:'对外公开',hidden:'持链接可访问',private:'对外关闭',paused:'对外访问已暂停'} as Record<string,string>)[props.file?.visibility || ''] || '未设置')
const queueProgress = computed(() => props.file ? moderationQueueText(props.file.securityStatus, props.file.queueAhead ?? props.file.queue_ahead, props.file.etaSeconds ?? props.file.eta_seconds) : '')
let previewRevision=0,scanRevision=0,previewController:AbortController|null=null
function resetPreview(){previewRevision++;scanRevision++;previewController?.abort();previewController=null;previewUrl.value='';previewLoading.value=false;previewError.value='';textPreview.value='';textLoaded.value=false;textTruncated.value=false;textBinary.value=false;scans.value=[];scanLoading.value=false;scanError.value=''}
async function loadPreview(){if(!canReview.value||!props.file||previewLoading.value||!previewable.value)return;const file=props.file,current=++previewRevision;previewController?.abort();const controller=new AbortController();previewController=controller;previewLoading.value=true;previewError.value='';try{if(kind.value==='text'){const content=await getReviewText(file,controller.signal);if(visible.value&&props.file?.fileId===file.fileId&&current===previewRevision){textPreview.value=content.text;textTruncated.value=content.truncated;textBinary.value=content.binary;textLoaded.value=true}}else{const url=await getReviewUrl(file);if(visible.value&&props.file?.fileId===file.fileId&&current===previewRevision)previewUrl.value=url}}catch(error){if(current===previewRevision&&!(error instanceof DOMException&&error.name==='AbortError'))previewError.value=errorMessage(error)}finally{if(current===previewRevision){previewLoading.value=false;if(previewController===controller)previewController=null}}}
function previewFailed(){previewUrl.value='';previewError.value='预览加载失败，可关闭后重新打开，或下载审查副本。'}
async function download(){if(!canReview.value||!props.file||downloadBusy.value)return;downloadBusy.value=true;try{await downloadReview(props.file);ElMessage.success('审查副本已下载')}catch(error){ElMessage.error(errorMessage(error))}finally{downloadBusy.value=false}}
async function loadScans(){if(!canReadScans.value||!props.file||scanLoading.value)return;const file=props.file,current=++scanRevision;scanLoading.value=true;scanError.value='';try{const rows=(await getScans({fileId:file.fileId,pageSize:100})).rows;if(visible.value&&props.file?.fileId===file.fileId&&current===scanRevision)scans.value=rows}catch(error){if(current===scanRevision)scanError.value=errorMessage(error)}finally{if(current===scanRevision)scanLoading.value=false}}
function emitReview(action:FileReviewAction){if(!canReview.value||!props.file)return;emit('review',props.file,action)}
const statusText=(status:string)=>securityStatusInfo(status).label
const sourceText=(source:string)=>({manual:'人工复核',ai:'AI 模型检测',local:'AI 审核前置解析',clamav:'恶意程序签名检测',rule:'AI 审核规则',legacy:'历史记录'} as Record<string,string>)[source]||'AI 安全检测'
const tagType=(status:string):'success'|'warning'|'danger'|'info'=>['normal','approved'].includes(status)?'success':status==='blocked'?'danger':['pending','processing','manual_review'].includes(status)?'warning':'info'
watch([visible,()=>props.file?.fileId,canReview,canReadScans],([open,id])=>{if(!open||!id){resetPreview();return}resetPreview();void loadPreview();void loadScans()})
</script>

<style scoped>
:global(.management-file-dialog){max-height:calc(100vh - 32px);overflow-y:auto}.file-detail{display:grid;gap:16px}.facts{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:1px;border:1px solid var(--el-border-color-lighter);border-radius:10px;overflow:hidden;background:var(--el-border-color-lighter)}.facts>div{display:grid;gap:5px;padding:12px;background:var(--el-bg-color)}.facts span{font-size:12px;color:var(--el-text-color-secondary)}.facts strong{font-size:13px;overflow-wrap:anywhere}.preview-panel,.security-panel,.scan-panel{padding:16px;border:1px solid var(--el-border-color-lighter);border-radius:10px;background:var(--el-bg-color)}h3{margin:0;font-size:16px}.preview-panel>header,.section-title{display:flex;align-items:flex-start;justify-content:space-between;gap:12px}.preview-panel header p{margin:5px 0 0;font-size:12px;color:var(--el-text-color-secondary)}.preview-stage{display:flex;align-items:flex-start;justify-content:center;min-height:280px;max-height:58vh;margin-top:14px;border-radius:8px;overflow:auto;background:#0d1117}.preview-stage img{display:block;max-width:100%;max-height:58vh;height:auto;margin:0 auto}.preview-stage video{max-width:100%;max-height:58vh;margin:auto}.preview-stage audio{width:min(640px,90%);margin:auto}.preview-stage iframe{width:100%;height:55vh;border:0;background:white}.preview-authorizing{display:flex;align-items:center;justify-content:center;gap:10px;min-height:128px;margin:12px 0 0;color:var(--el-text-color-secondary);font-size:13px}.preview-authorizing span{width:9px;height:9px;border-radius:50%;background:var(--el-color-primary);box-shadow:18px 0 var(--el-color-primary-light-5),36px 0 var(--el-color-primary-light-8);animation:preview-pulse 1.1s ease-in-out infinite}@keyframes preview-pulse{50%{opacity:.35;transform:translateX(18px)}}.security-panel h3,.scan-panel>.section-title{margin-bottom:12px}.timeline{list-style:none;margin:0;padding:0;display:grid;gap:10px}.timeline li{padding:12px;border-radius:8px;background:var(--el-fill-color-light)}.timeline li>div{display:flex;align-items:center;gap:9px;flex-wrap:wrap}.timeline time{margin-left:auto;font-size:12px;color:var(--el-text-color-secondary)}.timeline p{margin:8px 0 0;line-height:1.65;overflow-wrap:anywhere}.timeline details{margin-top:8px;font-size:12px;color:var(--el-text-color-secondary)}.timeline summary{cursor:pointer;color:var(--el-color-primary)}.dialog-actions{display:flex;justify-content:flex-end;flex-wrap:wrap;gap:8px}.dialog-actions .el-button{margin-left:0}@media(max-width:700px){.facts{grid-template-columns:repeat(2,minmax(0,1fr))}.preview-stage{min-height:200px}.preview-stage iframe{height:48vh}.timeline time{width:100%;margin-left:0}.dialog-actions{justify-content:stretch}.dialog-actions .el-button{flex:1}}
.text-preview{margin-top:14px}.text-preview>p{margin:0 0 8px;color:var(--el-text-color-secondary);font-size:12px}.text-preview pre{box-sizing:border-box;max-height:48vh;margin:0;padding:14px;overflow:auto;border-radius:8px;background:#0d1117;color:#e6edf3;white-space:pre-wrap;overflow-wrap:anywhere;font:12px/1.65 ui-monospace,SFMono-Regular,Menlo,Consolas,monospace}
</style>
