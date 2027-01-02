<template>
  <el-card v-if="member || policy || tasks.length" shadow="never" class="guest-card" @dragover.prevent @drop.prevent="drop">
    <template #header><div class="section-heading"><h2>{{ member ? (fastHost ? '账号高速上传' : '账号上传') : policy?.anonymousEnabled ? (fastHost ? '游客高速上传' : '游客上传') : '游客文件管理' }}</h2><a v-if="member" :href="`${accountBase}/admin/pan/files`">进入我的文件</a><a v-else :href="`${accountBase}/admin/login`">登录后上传</a></div></template>
    <el-alert v-if="policyError" :title="policyError" type="warning" :closable="false" />
    <template v-if="member || policy?.anonymousEnabled"><p class="secondary">{{ member ? (memberPaid ? '文件归当前付费账号管理' : '文件归当前登录账号管理，并计入个人使用额度') : '无需登录、不设个人额度；文件不归属账号，请分别保存撤回凭证' }}，单文件最大 {{ maxFileBytes > 0 ? sizeText(maxFileBytes) : '不限制' }}；支持断点续传和并行分片。文件保存后即可按访问权限使用，后台检测发现明确违规时会限制访问。</p><div class="guest-upload-zone"><span class="kind-tile"><WyIcon :d="iUpload" /></span><strong>拖入、粘贴文件或选择上传</strong><div class="guest-upload-buttons"><el-button type="primary" @click="fileInput?.click()"><WyIcon :d="iPlus" /><span>选择文件</span></el-button><el-button @click="folderInput?.click()"><WyIcon :d="iFolder" /><span>选择文件夹</span></el-button></div></div><div class="guest-preset"><el-select v-if="memberPaid" v-model="preset.visibility" aria-label="付费账号文件可见性"><el-option label="仅自己可见" value="private" /><el-option label="仅链接访问" value="hidden" /><el-option label="公开展示" value="public" /></el-select><strong v-else class="preset-fixed">免费存储：审核通过后固定公开展示</strong><el-input v-model="preset.extractionCode" name="guest-upload-access-code" type="password" show-password maxlength="32" placeholder="提取码（可选，4–32字符）" aria-label="文件提取码" autocomplete="new-password" data-1p-ignore data-lpignore="true" data-form-type="other" :readonly="!codeInputActive" @focus="codeInputActive = true" /><span>设置会在加入队列时固定；登录文件归入当前账号，游客凭证中不保存明文提取码。</span></div></template>
    <p v-if="!member && policy && !policy.anonymousEnabled" class="secondary">请先登录账号，再选择文件或拖入文件。</p>
    <p v-if="!member && policy?.anonymousEnabled" class="secondary">游客撤回凭证只保留在当前标签页。关闭前请保存凭证文件，并妥善保管。</p>
    <div class="guest-tools"><el-button v-if="!member" @click="credentialInput?.click()">导入游客凭证</el-button><el-button v-if="tasks.some(task => task.fileId && (task.detailUrl || task.previewUrl || task.downloadUrl))" type="primary" plain @click="copyAvailable">复制全部可用链接</el-button><el-button v-if="tasks.some(task => ['complete', 'cancelled', 'revoked'].includes(task.state))" link @click="clearFinished">清理已结束记录</el-button></div>
    <input ref="fileInput" type="file" multiple hidden @change="selectFiles" /><input ref="folderInput" type="file" multiple webkitdirectory directory hidden @change="selectFiles" /><input ref="resumeInput" type="file" hidden @change="selectedResume" /><input ref="credentialInput" type="file" accept="application/json,.json" hidden @change="importCredential" />
    <article v-for="task in tasks" :key="task.key" class="guest-task" :class="{ 'is-complete': task.state === 'complete' }">
      <div class="guest-task-title"><FileTile :name="task.name" :size="42" /><strong>{{ task.name }}</strong><span>{{ sizeText(task.size) }} · {{ labels[task.state] }}</span></div>
      <el-progress v-if="task.state !== 'complete'" :percentage="task.progress" :status="task.state === 'error' ? 'exception' : task.state === 'paused' ? 'warning' : undefined" :stroke-width="6" />
      <p v-if="task.message" class="secondary" :class="{ 'guest-error': task.state === 'error' }">{{ task.message }}</p>
      <section v-if="task.state === 'complete' && task.fileId" class="guest-result"><div class="guest-result-line"><div class="guest-result-copy"><div class="guest-result-status"><el-tag size="small" :type="['normal','approved'].includes(task.securityStatus || '') ? 'success' : task.securityStatus === 'blocked' ? 'danger' : 'info'">{{ task.securitySummary?.displayStatus || deliveryStatus(task.securityStatus) }}</el-tag><span>{{ deliverySummary(task) }}</span></div><small>访问范围：{{ task.visibility === 'public' || task.targetVisibility === 'public' ? '公开展示' : task.visibility === 'private' || task.targetVisibility === 'private' ? '仅当前账号' : '持链接者可访问' }}<template v-if="task.passwordRequired">，需要提取码</template></small></div><div class="guest-result-actions"><a v-if="task.detailUrl" class="result-primary" :href="task.detailUrl" target="_blank" rel="noopener">查看详情</a><el-button v-if="task.previewUrl || task.downloadUrl" type="primary" plain @click="copyLink(task)">复制链接</el-button><el-button v-if="!member && task.uploadToken" plain @click="exportCredential(task)">保存凭证</el-button><el-button link type="danger" @click="revoke(task)">撤回</el-button></div></div><small v-if="!member && task.uploadToken" class="credential-note">撤回凭证请单独保存，它不是分享链接。</small></section>
      <div v-if="task.state !== 'complete'" class="guest-actions">
        <el-button v-if="['queued','uploading','completing'].includes(task.state)" link @click="pause(task)">暂停</el-button>
        <el-button v-if="['paused','error'].includes(task.state)" link type="primary" @click="resume(task)">{{ task.file ? '继续上传' : '选择原文件继续' }}</el-button>
        <el-button v-if="!['complete','cancelled','cancelling','revoked'].includes(task.state)" link type="danger" @click="cancel(task)">取消上传</el-button>
        <el-button v-if="!member && task.uploadToken && !['cancelled','revoked'].includes(task.state)" link @click="exportCredential(task)">保存续传凭证</el-button>
      </div>
    </article>
  </el-card>
  <el-alert v-else-if="policyError" :title="policyError" type="info" :closable="false" class="guest-policy-error"><a :href="`${accountBase}/admin/pan/upload`">前往文件上传</a></el-alert>
</template>
<script setup lang="ts">
import FileTile from '@/components/FileTile.vue'
import { computed, markRaw, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue'
import { ElMessage, ElMessageBox } from 'element-plus'
import WyIcon from '@/components/WyIcon.vue'
import { iFolder, iPlus, iUpload } from '@/icons/line'
import { PortalError, sizeText } from './api'
import { cancelGuestSession, finishGuestSession, getGuestPolicy, getGuestSession, newGuestSession, putGuestPart, revokeGuestFile, type GuestSession, type UploadPolicy } from './guest-api'
import { batchPanFiles, cancelPanUpload, completePanUpload, createPanUpload, getPanQuota, getPanUpload, PanApiError, putPanPart, revokePanUploadFile, type SecurityQueue, type UploadDelivery, type UploadSession } from '@/api/pan'
import { getToken } from '@/utils/auth'
import { uploadOnlineUrl } from '@/utils/pan-media'
import { fastUploadGrant, initializeFastUpload, transferConfig } from '@/utils/pan-transfer'
type State = 'queued' | 'uploading' | 'completing' | 'paused' | 'error' | 'complete' | 'cancelling' | 'cancelled' | 'revoked'
interface GuestTask extends Partial<GuestSession> { key: string; name: string; size: number; lastModified: number; state: State; progress: number; message: string; uploadId?: string; uploadToken?: string; fileId?: string | null; expiresAt?: string; file?: File; controller?: AbortController; extractionCode?: string; selected?: boolean; pollCount?: number }
const props=defineProps<{loggedIn?:boolean}>()
const emit = defineEmits<{ (event: 'upload-identity', label: string): void }>()
const storeKey = 'rustpan.guest-upload.v1', policy = ref<UploadPolicy>(), policyError = ref(''), tasks = ref<GuestTask[]>([]), fileInput = ref<HTMLInputElement>(), folderInput = ref<HTMLInputElement>(), resumeInput = ref<HTMLInputElement>(), credentialInput = ref<HTMLInputElement>(), resumeTarget = ref<GuestTask>()
const member=ref(false),memberPaid=ref(false),memberMaxBytes=ref(0),memberLoading=ref(false),accountBase=ref(location.origin)
const maxFileBytes=computed(()=>member.value?memberMaxBytes.value:Number(policy.value?.maxFileBytes||0))
const uploadEnabled=computed(()=>member.value||policy.value?.anonymousEnabled===true)
const preset=reactive({visibility:'public' as 'public'|'hidden'|'private',extractionCode:''}), codeInputActive=ref(false)
const fastHost=document.documentElement.dataset.uploadHost === location.hostname
const labels: Record<State, string> = { queued: '等待上传', uploading: '上传中', completing: '正在保存', paused: '已暂停', error: '未完成', complete: '上传完成', cancelling: '正在取消', cancelled: '已取消', revoked: '已撤回' }
let activeUploads = 0, alive = true
const message = (error: unknown) => error instanceof Error ? error.message : '操作失败，请重试'
function ticket(task: GuestTask) { return { version: 1, siteOrigin: location.origin, key: task.key, name: task.name, size: task.size, lastModified: task.lastModified, uploadId: task.uploadId, uploadToken: task.uploadToken, fileId: task.fileId, expiresAt: task.expiresAt, state: task.state, progress: task.progress, targetVisibility:task.targetVisibility, visibility:task.visibility, passwordRequired:task.passwordRequired, securityStatus:task.securityStatus, detailUrl:task.detailUrl, downloadUrl:task.downloadUrl, previewUrl:task.previewUrl } }
function persist() { try { sessionStorage.setItem(storeKey, JSON.stringify(tasks.value.filter(task => task.uploadId && task.uploadToken).slice(-50).map(ticket))) } catch { /* Export remains available if session storage is blocked. */ } }
function parseTicket(value: unknown): GuestTask {
  const v = value as Record<string, unknown>; if (!v || v.version !== 1 || v.siteOrigin !== location.origin || typeof v.name !== 'string' || v.name.length > 180 || !Number.isSafeInteger(v.size) || Number(v.size) < 0 || typeof v.uploadId !== 'string' || !/^[a-f0-9]{32}$/.test(v.uploadId) || typeof v.uploadToken !== 'string' || !/^[a-f0-9]{64}$/.test(v.uploadToken) || (v.fileId !== undefined && (typeof v.fileId !== 'string' || !/^[a-f0-9]{32}$/.test(v.fileId)))) throw new Error('此凭证格式无效，或不属于当前站点')
  return { key: v.uploadId, name: v.name, size: Number(v.size), lastModified: Number(v.lastModified) || 0, uploadId: v.uploadId, uploadToken: v.uploadToken, fileId: v.fileId as string | undefined, expiresAt: typeof v.expiresAt === 'string' ? v.expiresAt : undefined, state: v.state === 'revoked' ? 'revoked' : v.state === 'cancelled' ? 'cancelled' : v.fileId ? 'complete' : 'paused', progress: v.fileId ? 100 : Math.min(99, Math.max(0, Number(v.progress) || 0)), message: v.fileId ? '' : '选择同一文件可继续上传。',targetVisibility:v.targetVisibility==='public'?'public':'hidden',visibility:v.visibility==='public'?'public':v.visibility==='hidden'?'hidden':undefined,passwordRequired:v.passwordRequired===true,securityStatus:typeof v.securityStatus==='string'?v.securityStatus:undefined,detailUrl:typeof v.detailUrl==='string'?v.detailUrl:undefined,downloadUrl:typeof v.downloadUrl==='string'?v.downloadUrl:undefined,previewUrl:uploadOnlineUrl(v.name, typeof v.previewUrl==='string'?v.previewUrl:undefined) }
}
function addFiles(files: File[]) {
  if (!uploadEnabled.value) { ElMessage.warning('当前未开放上传'); return }
  let rejected = 0
  for (const file of files) { if ((maxFileBytes.value > 0 && file.size > maxFileBytes.value) || tasks.value.filter(task => !['cancelled','revoked'].includes(task.state)).length >= 50) { rejected++; continue } if (tasks.value.some(task => task.name === file.name && task.size === file.size && task.lastModified === file.lastModified && !['cancelled','revoked','complete'].includes(task.state))) continue; tasks.value.push({ key: crypto.randomUUID(), name: file.name, size: file.size, lastModified: file.lastModified, state: 'queued', progress: 0, message: '', file: markRaw(file),targetVisibility:preset.visibility,extractionCode:preset.extractionCode||undefined }) }
  if (rejected) ElMessage.warning(`${rejected} 个文件超出大小限制或50项任务上限`); void pump()
}
function selectFiles(event: Event) { const input = event.target as HTMLInputElement; addFiles(Array.from(input.files || [])); input.value = '' }
function drop(event: DragEvent) { if (event.dataTransfer?.files.length) addFiles(Array.from(event.dataTransfer.files)) }
function paste(event:ClipboardEvent){if(!uploadEnabled.value||(event.target instanceof Element&&event.target.closest('input, textarea, [contenteditable="true"], .el-dialog')))return;const files=event.clipboardData?.files;if(!files?.length)return;event.preventDefault();addFiles(Array.from(files));ElMessage.info(`已读取 ${files.length} 个粘贴文件`)}
function pause(task: GuestTask) { task.state = 'paused'; task.controller?.abort(); task.message = '可继续上传，或保存凭证后重新选择原文件。'; persist() }
function resume(task: GuestTask) { if (!uploadEnabled.value) { ElMessage.warning('当前未开放上传'); return } if (!task.file) { resumeTarget.value = task; resumeInput.value?.click(); return } task.state = 'queued'; task.message = ''; void pump() }
function selectedResume(event: Event) { const input = event.target as HTMLInputElement, file = input.files?.[0], task = resumeTarget.value; input.value = ''; if (!file || !task) return; if (file.name !== task.name || file.size !== task.size) { ElMessage.warning('请选择名称与大小相同的原文件'); return } task.file = markRaw(file); task.state = 'queued'; task.message = ''; void pump() }
async function cancel(task: GuestTask) { task.state = 'cancelling'; task.controller?.abort(); try { if (task.uploadId) { if(member.value){await cancelPanUpload(task.uploadId);const current=await getPanUpload(task.uploadId);if(current.fileId){task.fileId=current.fileId;await batchPanFiles('trash',[current.fileId])}}else if(task.uploadToken){await cancelGuestSession(task.uploadId, task.uploadToken); const current = await getGuestSession(task.uploadId, task.uploadToken); if (current.fileId) { task.fileId = current.fileId; await revokeGuestFile(current.fileId, task.uploadToken) }}} task.state = 'cancelled'; task.message = ''; task.file = undefined; persist() } catch (error) { task.state = 'error'; task.message = message(error); persist() } }
async function verify(file: File, session: GuestSession) { if (!session.parts.length) return; if (!crypto.subtle) throw new Error('浏览器无法验证续传内容，请取消原任务后重传'); for (const part of session.parts) { const bytes = await file.slice(part.partIndex * session.chunkBytes, part.partIndex * session.chunkBytes + part.byteSize).arrayBuffer(); const sha = [...new Uint8Array(await crypto.subtle.digest('SHA-256', bytes))].map(byte => byte.toString(16).padStart(2, '0')).join(''); if (sha !== part.sha256) throw new Error('文件内容与原上传不一致，请选择原文件或取消后重传') } }
async function upload(task: GuestTask) {
  if (!task.file) { task.state = 'paused'; return } task.state = 'uploading'; task.controller = markRaw(new AbortController()); const signal = task.controller.signal
  try {
    let session: GuestSession|UploadSession
    if (task.uploadId && (member.value || task.uploadToken)) session = member.value ? await getPanUpload(task.uploadId) : await getGuestSession(task.uploadId, task.uploadToken!)
    else if(member.value){session=await createPanUpload(task.file,0,{visibility:task.targetVisibility||'private',extractionCode:task.extractionCode});task.uploadId=session.uploadId;task.expiresAt=session.expiresAt}
    else { session = await newGuestSession(task.file,{visibility:task.targetVisibility==='public'?'public':'hidden',extractionCode:task.extractionCode}); if (!session.uploadToken) throw new Error('未取得游客上传凭证，请重试'); task.uploadId = session.uploadId; task.uploadToken = session.uploadToken; task.expiresAt = session.expiresAt; persist() }
    if (signal.aborted) { if (['cancelled','cancelling'].includes(task.state)) member.value?await cancelPanUpload(session.uploadId):await cancelGuestSession(session.uploadId, task.uploadToken!); return }
    if (session.fileId) { applyDelivery(task,session);task.state = 'complete'; task.progress = 100; task.file = undefined; persist();scheduleStatus(task);return }
    if (session.status !== 'open') throw new Error('上传会话已结束，请取消记录后重新上传')
    await verify(task.file, session); const received = new Set(session.parts.map(part => part.partIndex)),pending=Array.from({length:session.partCount},(_,index)=>index).filter(index=>!received.has(index)); let complete = session.parts.reduce((total, part) => total + part.byteSize, 0),cursor=0;const inFlight=new Map<number,number>()
    const update=()=>{task.progress=Math.min(99,Math.round((complete+[...inFlight.values()].reduce((sum,value)=>sum+value,0))/Math.max(1,task.size)*100))}
    const worker=async()=>{while(cursor<pending.length){const index=pending[cursor++],part=task.file!.slice(index*session.chunkBytes,Math.min(task.size,(index+1)*session.chunkBytes));for(let attempt=0;;attempt++){if(signal.aborted)throw new DOMException('已暂停','AbortError');try{const progress=(loaded:number)=>{if(task.state==='uploading'){inFlight.set(index,loaded);update()}};member.value?await putPanPart(session.uploadId,index,part,signal,progress):await putGuestPart(session.uploadId,task.uploadToken!,index,part,signal,progress);break}catch(error){if(signal.aborted||attempt>=2||!((error instanceof PortalError)||(error instanceof PanApiError))||![0,409,429,500,502,503,504].includes(error.status))throw error;task.message='连接暂时中断，正在重试…';await new Promise(resolve=>setTimeout(resolve,(attempt+1)*1500))}}inFlight.delete(index);complete+=part.size;task.message='';update();persist()}}
    await Promise.all(Array.from({length:Math.min(session.partConcurrency||1,pending.length)},worker))
    if (signal.aborted) throw new DOMException('已暂停', 'AbortError'); task.state = 'completing'; const done = member.value?await completePanUpload(session.uploadId,signal):await finishGuestSession(session.uploadId, task.uploadToken!, signal); applyDelivery(task,done);task.state = 'complete'; task.progress = 100; task.message = ''; task.file = undefined;scheduleStatus(task)
  } catch (error) { if (!['paused','cancelled','cancelling'].includes(task.state)) { task.state = 'error'; task.message = message(error) } }
  finally { task.controller = undefined; persist() }
}
async function pump() { while(alive&&activeUploads<2){const task=tasks.value.find(item=>item.state==='queued');if(!task)return;activeUploads++;void upload(task).finally(()=>{activeUploads--;void pump()})} }
async function revoke(task: GuestTask) { if (!task.fileId || (!member.value&&!task.uploadToken)) return; try { await ElMessageBox.confirm('撤回文件后，原链接将无法下载。', member.value?'移入回收站':'撤回游客文件', { type: 'warning', confirmButtonText: '确认撤回', cancelButtonText: '取消' }); if(member.value&&fastUploadGrant()&&task.uploadId)await revokePanUploadFile(task.uploadId);else if(member.value)await batchPanFiles('trash',[task.fileId]);else await revokeGuestFile(task.fileId, task.uploadToken!); task.state = 'revoked'; task.message = '文件已撤回'; task.file = undefined; persist(); ElMessage.success('文件已撤回') } catch (error) { if (error !== 'cancel' && error !== 'close') ElMessage.error(message(error)) } }
function exportCredential(task: GuestTask) { const url = URL.createObjectURL(new Blob([JSON.stringify(ticket(task), null, 2)], { type: 'application/json' })); const link = document.createElement('a'); link.href = url; link.download = `rustpan-revoke-${task.fileId || task.uploadId}.json`; link.click(); setTimeout(() => URL.revokeObjectURL(url), 1000) }
async function importCredential(event: Event) { const input = event.target as HTMLInputElement, file = input.files?.[0]; input.value = ''; if (!file) return; try { if (file.size > 8192) throw new Error('凭证文件过大'); const task = parseTicket(JSON.parse(await file.text())); if (tasks.value.some(item => item.uploadId === task.uploadId)) { ElMessage.info('该凭证已在当前列表'); return } if (tasks.value.length >= 50) throw new Error('请先清理不需要的记录'); tasks.value.push(task); persist(); ElMessage.success('凭证已导入，可继续上传或撤回对应文件') } catch (error) { ElMessage.error(message(error)) } }
function applyDelivery(task:GuestTask,value:GuestSession|UploadSession|UploadDelivery){Object.assign(task,{fileId:value.fileId,securityStatus:value.securityStatus,securitySummary:value.securitySummary,contentAllowed:value.contentAllowed,referenceAllowed:value.referenceAllowed,queueAhead:value.queueAhead,etaSeconds:value.etaSeconds,targetVisibility:('targetVisibility' in value&&value.targetVisibility)||task.targetVisibility,visibility:value.visibility,passwordRequired:value.passwordRequired,detailUrl:value.detailUrl,downloadUrl:value.downloadUrl,previewUrl:uploadOnlineUrl(task.name, value.previewUrl)})}
function queueOf(task:GuestTask):SecurityQueue|undefined{return task.securitySummary?.queue}
function summaryEstimate(task:GuestTask){return task.securitySummary}
function positiveNumber(value:unknown){if(value===null||value===undefined||value==='')return undefined;const parsed=Number(value);return Number.isFinite(parsed)&&parsed>=0?parsed:undefined}
function durationText(value:unknown){const seconds=positiveNumber(value);if(seconds===undefined)return'';if(seconds<5)return'即将';if(seconds<60)return`约 ${Math.ceil(seconds)} 秒后`;if(seconds<3600)return`约 ${Math.ceil(seconds/60)} 分钟后`;return`约 ${Math.ceil(seconds/3600)} 小时后`}
function queueText(task:GuestTask){const queue=queueOf(task),summary=summaryEstimate(task);if(queue?.message)return queue.message;if(!['pending','processing'].includes(task.securityStatus||'')&&!['queued','retry_wait','processing'].includes(queue?.status||''))return'';if(task.securityStatus==='processing'||queue?.status==='processing'){if(queue?.message)return queue.message;const eta=durationText(queue?.estimatedCompletionSeconds??summary?.etaSeconds??task.etaSeconds);return eta?`${eta}完成检测`:'AI 正在检测此文件'}const ahead=positiveNumber(queue?.ahead??summary?.queueAhead??task.queueAhead)??(positiveNumber(queue?.position)===undefined?undefined:Math.max(0,Number(queue?.position)-1)),eta=durationText(queue?.estimatedStartSeconds??summary?.etaSeconds??task.etaSeconds);if(ahead===undefined)return queue?.message||(eta?`${eta}开始检测`:task.securityStatus==='pending'?'已进入队列，正在计算前方文件数量和预计时间':'');return`${ahead?`前方还有 ${ahead} 个文件`:'前方没有其他文件'}${eta?`，${eta}开始检测`:'，即将开始检测'}`}
function deliveryStatus(status?:string){return ({pending:'待检测',processing:'检测中',manual_review:'可能有风险',normal:'已通过',approved:'已通过',blocked:'未通过'} as Record<string,string>)[status||'']||'待确认'}
function deliverySummary(task:GuestTask){return queueText(task)||task.securitySummary?.description||(task.securityStatus==='pending'?'已进入安全检测队列，正在计算等待时间':task.securityStatus==='processing'?'AI 正在检查文件内容':'检测结论将在文件详情中持续更新')}
function deliveryText(task:GuestTask){const name=task.name,lines=[name,`审核状态：${task.securitySummary?.displayStatus || deliveryStatus(task.securityStatus)}`,task.detailUrl?`详情：${task.detailUrl}`:''];if(task.previewUrl)lines.push(`预览：${task.previewUrl}`,`HTML：<a href="${task.previewUrl}">${name}</a>`,`UBB：[url=${task.previewUrl}]${name}[/url]`);if(task.downloadUrl)lines.push(`下载：${task.downloadUrl}`);return lines.filter(Boolean).join('\n')}
async function copyText(value:string){try{await navigator.clipboard.writeText(value);ElMessage.success('交付信息已复制')}catch{ElMessage.error('复制失败，请保存凭证以保留文件编号')}}
async function copyLink(task: GuestTask) { if (task.fileId) await copyText(deliveryText(task)) }
function copySelected(){const text=tasks.value.filter(task=>task.selected&&task.fileId).map(deliveryText).join('\n\n');if(text)void copyText(text)}
function copyAvailable(){const text=tasks.value.filter(task=>task.fileId&&(task.detailUrl||task.previewUrl||task.downloadUrl)).map(deliveryText).join('\n\n');if(text)void copyText(text)}
function scheduleStatus(task:GuestTask){if(!alive||!task.uploadId||(!member.value&&!task.uploadToken)||(!['pending','processing'].includes(task.securityStatus||'')&&!task.securitySummary?.asyncModeration)||queueOf(task)?.status==='repair_wait'||(task.pollCount||0)>=75)return;task.pollCount=(task.pollCount||0)+1;window.setTimeout(async()=>{if(!alive||task.state!=='complete'||!task.uploadId||(!member.value&&!task.uploadToken))return;try{const value=member.value?await getPanUpload(task.uploadId):await getGuestSession(task.uploadId,task.uploadToken!);applyDelivery(task,value);persist();scheduleStatus(task)}catch(error){task.message=message(error)}},8000)}
async function clearFinished() { try { if (tasks.value.some(task => task.state === 'complete')) await ElMessageBox.confirm('清理记录前请先保存撤回凭证；文件会保留，但本标签页将不再保有对应凭证。', '清理已结束记录', { type: 'warning', confirmButtonText: '已保存，清理记录', cancelButtonText: '保留记录' }); tasks.value = tasks.value.filter(task => !['complete','cancelled','revoked'].includes(task.state)); persist() } catch { /* Keep credentials when cleanup is cancelled. */ } }
async function activateMember(){if(member.value||memberLoading.value||(!props.loggedIn&&!getToken()&&!fastUploadGrant()))return;memberLoading.value=true;try{const quota=await getPanQuota();member.value=true;memberPaid.value=quota.paidEntitlement;memberMaxBytes.value=quota.maxFileBytes;preset.visibility='public';policyError.value=''}catch(error){if(fastUploadGrant())policyError.value=message(error)}finally{memberLoading.value=false}}
watch(()=>props.loggedIn,active=>{if(active)void activateMember()},{immediate:true})
onMounted(async () => { document.addEventListener('paste',paste);try{accountBase.value=(await transferConfig()).siteBaseUrl||location.origin;await initializeFastUpload()}catch(error){policyError.value=message(error)}await activateMember()
  if (fastHost) {
    if (!member.value && policyError.value) {
      emit('upload-identity', '验证失败')
      policyError.value = '账号授权验证失败，请返回主站重新进入高速上传。'
      return
    }
    emit('upload-identity', member.value ? (memberPaid.value ? '付费账号' : '已登录账号') : '游客上传')
  }
  if(!member.value){try { const saved = JSON.parse(sessionStorage.getItem(storeKey) || '[]'); if (Array.isArray(saved)) for (const item of saved.slice(-50)) { try {const task=parseTicket(item);tasks.value.push(task);if(task.state==='complete')scheduleStatus(task)} catch { /* Ignore invalid local records; never send their credentials. */ } } } catch { /* No persisted session. */ }} try { policy.value = await getGuestPolicy() } catch (error) { if(!member.value)policyError.value = message(error) } })
onBeforeUnmount(() => { document.removeEventListener('paste',paste);alive = false; for (const task of tasks.value) if (['uploading','completing'].includes(task.state)) pause(task); persist() })
</script>
<style scoped>
.guest-card :deep(> .el-card__body > .secondary) { margin: 0 0 14px; }
.guest-upload-zone { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 14px; min-height: 270px; padding: 28px 20px; border: 1.5px dashed var(--wy-border); border-radius: 14px; text-align: center; transition: border-color .15s, background .15s; }
.guest-upload-zone:hover { border-color: var(--el-color-primary); background: var(--wy-soft); }
.guest-upload-zone strong { font-size: 16px; font-weight: 600; }
.guest-upload-zone .kind-tile { --tile: 60px; }
.guest-upload-zone:hover .kind-tile { background: var(--wy-surface); }
.guest-upload-buttons { display: flex; flex-wrap: wrap; justify-content: center; gap: 8px; }
.guest-upload-buttons .el-button { min-width: 116px; margin: 0; }
.guest-preset { display: grid; grid-template-columns: minmax(150px, 1fr) minmax(220px, 1fr); align-items: center; gap: 10px 14px; margin: 16px 0; }
.guest-preset > span { grid-column: 1 / -1; color: var(--wy-muted); font-size: 13px; line-height: 1.7; }
.preset-fixed { font-size: 14px; font-weight: 600; }
.guest-tools { display: flex; flex-wrap: wrap; gap: 10px; }
.guest-tools .el-button { margin: 0; }
.guest-task { margin-top: 14px; padding-top: 14px; border-top: 1px solid var(--wy-line); }
.guest-task-title { display: flex; align-items: center; gap: 12px; }
.guest-task-title strong { flex: 1; min-width: 0; font-size: 14px; font-weight: 600; overflow-wrap: anywhere; }
.guest-task-title > span:last-child { flex-shrink: 0; color: var(--wy-muted); font-size: 13px; }
.guest-task .el-progress { margin-top: 12px; }
.guest-task > .secondary { margin: 8px 0 0; }
.guest-task .guest-error { color: var(--wy-danger-ink); }
.guest-actions { display: flex; flex-wrap: wrap; gap: 14px; margin-top: 10px; }
.guest-actions .el-button { margin: 0; }
.guest-result { margin-top: 10px; padding: 12px 14px; border-radius: 12px; background: var(--wy-soft); font-size: 13px; }
.guest-result-line { display: flex; align-items: center; justify-content: space-between; gap: 14px; }
.guest-result-copy { display: grid; gap: 4px; min-width: 0; }
.guest-result-status { display: flex; align-items: center; gap: 8px; min-width: 0; }
.guest-result-status > .el-tag { flex: 0 0 auto; }
.guest-result-status > span:last-child { min-width: 0; color: var(--wy-regular); line-height: 1.6; overflow-wrap: anywhere; }
.guest-result small { color: var(--wy-muted); font-size: 12px; line-height: 1.6; }
.guest-result-actions { display: flex; flex: 0 0 auto; flex-wrap: wrap; align-items: center; justify-content: flex-end; gap: 8px; }
.guest-result-actions .el-button { margin: 0; }
.result-primary { display: inline-flex; align-items: center; justify-content: center; min-height: 36px; padding: 6px 16px; border-radius: var(--wy-r-sm); background: var(--wy-ink); color: var(--wy-on-ink); font-size: 14px; font-weight: 500; }
.result-primary:hover { background: var(--wy-ink-hover); text-decoration: none; }
.guest-result .credential-note { display: block; margin-top: 8px; }
@media (max-width: 760px) {
  .guest-result-line { flex-direction: column; align-items: flex-start; }
  .guest-result-actions { justify-content: flex-start; }
}
@media (max-width: 680px) {
  .guest-upload-zone { min-height: 220px; padding: 22px 14px; }
  .guest-upload-buttons { width: 100%; }
  .guest-upload-buttons .el-button { flex: 1; min-width: 0; }
  .guest-preset { grid-template-columns: minmax(0, 1fr); }
  .guest-task-title { flex-wrap: wrap; }
  .guest-task-title strong { flex-basis: calc(100% - 50px); }
  .guest-task-title > span:last-child { padding-left: 50px; margin-top: -8px; }
}
</style>
