<template>
  <div class="app-container api-page">
    <header><h1>开放接口</h1><p>使用 API Key 从脚本管理自己的文件。Key 只在签发时显示，请妥善保存。</p></header>
    <el-alert v-if="error" :title="error" type="error" show-icon :closable="false" />
    <div class="api-layout">
      <section v-loading="loading" class="list-card key-card">
        <div class="list-tools"><h2>我的 API Key</h2><div class="tools-end"><button class="icon-btn" type="button" aria-label="刷新" title="刷新" :disabled="loading" @click="load"><WyIcon :d="iRefresh" /></button></div></div>
        <template v-if="keyInfo"><div class="key-line"><WyIcon :d="iKey" /><code>{{ keyInfo.keyPrefix }}••••••••</code><el-tag size="small" :type="active ? 'success' : 'info'">{{ active ? '有效' : '已撤销或到期' }}</el-tag></div>
          <dl class="kv-list"><div><dt>有效期至</dt><dd>{{ formatPanTime(keyInfo.expiresAt) }}</dd></div><div><dt>最近使用</dt><dd>{{ keyInfo.lastUsedAt ? formatPanTime(keyInfo.lastUsedAt) : '尚未使用' }}</dd></div><div><dt>权限</dt><dd>{{ scopeLabels(keyInfo.scopes) }}</dd></div></dl></template>
        <el-empty v-else description="尚未签发 API Key" :image-size="72" />
        <div class="actions"><el-button type="primary" @click="openIssue">{{ keyInfo ? '重新签发 Key' : '签发 Key' }}</el-button><el-button v-if="active" type="danger" plain :loading="busy" @click="revoke">撤销 Key</el-button></div>
      </section>
      <section class="list-card docs">
        <h2>调用方式</h2>
        <p>请求头使用 <code>Authorization: Bearer YOUR_API_KEY</code>。所有请求继续校验当前账户权限和上传额度，审核完成前文件不能公开下载。</p>
        <ul class="endpoints"><li v-for="item in endpoints" :key="`${item.method} ${item.url}`"><b :class="`is-${item.method.toLowerCase()}`">{{ item.method }}</b><code>{{ item.url }}</code><span>{{ item.description }}</span></li></ul>
        <h3>分片上传</h3>
        <p>先创建会话，按返回的 <code>chunkBytes</code> 上传各分片，再提交完成。重复提交同一会话会返回同一个文件。</p>
        <pre><code>{{ example }}</code></pre>
        <h3>取消未完成上传，释放并发名额</h3>
        <p>请保存创建会话返回的 <code>uploadId</code>。暂停或中断请求会保留续传会话，仍占用上传名额；放弃上传时，用具有 <code>upload</code> 权限的 API Key 调用取消接口：</p>
        <pre><code>{{ cancelExample }}</code></pre>
        <p>将 <code>UPLOAD_ID</code> 换成会话 ID。返回 <code>status: canceled</code> 后释放并发名额和账户预留空间；正在写入的暂存文件会在写入退出后清理。重复取消可安全重试，已完成会话返回 <code>completed</code>，不会删除已保存文件。</p>
        <p>超时后先用 <code>GET /api/pan/uploads/{id}</code> 查询状态，再续传或取消，避免重复新建会话。无需增加 <code>delete</code> 权限；兼容入口的 <code>action=delete</code> 用于删除文件，不能取消上传会话。</p>
        <h3>兼容入口</h3>
        <p>/pan/api 支持 me、files、info、links、delete、pack_download。旧查询参数 api_key 仅用于兼容，推荐使用请求头。上传表单支持 file / myfile；api_key、name、size 和 maxOverageCents 字段需在 file / myfile 之前。maxOverageCents 为本次超额空间费用上限（整数分），默认 0，表示不允许扣余额；只有已购付费权益且额度、余额满足时才可产生超额费。新 Key 不开放系统管理接口。</p>
      </section>
    </div>
    <el-dialog v-model="issuing" title="签发 API Key" width="min(520px, calc(100vw - 32px))" :close-on-click-modal="!busy" :show-close="!busy">
      <el-alert title="重新签发会立即使旧 Key 失效；依赖旧 Key 的任务需要更新凭据。" type="warning" show-icon :closable="false" />
      <el-form label-position="top"><el-form-item label="允许的操作"><el-checkbox-group v-model="scopes"><el-checkbox v-for="item in scopeOptions" :key="item.value" :value="item.value">{{ item.label }}</el-checkbox></el-checkbox-group></el-form-item><el-form-item label="有效天数"><el-input-number v-model="days" :min="1" :max="365" /></el-form-item></el-form>
      <template #footer><el-button :disabled="busy" @click="issuing = false">取消</el-button><el-button type="primary" :disabled="!scopes.length" :loading="busy" @click="issue">确认签发</el-button></template>
    </el-dialog>
    <el-dialog v-model="showSecret" title="请保存新的 API Key" width="min(560px, calc(100vw - 32px))" :close-on-click-modal="false" @closed="secret = ''"><el-alert title="关闭后无法再次查看完整 Key。" type="warning" show-icon :closable="false" /><el-input v-model="secret" type="password" readonly show-password aria-label="新API Key" autocomplete="off" /><template #footer><el-button @click="showSecret = false">我已保存</el-button><el-button type="primary" @click="copy">复制 Key</el-button></template></el-dialog>
  </div>
</template>
<script setup lang="ts">
import { computed, onMounted, onBeforeUnmount, ref } from 'vue'
import WyIcon from '@/components/WyIcon.vue'
import { iKey, iRefresh } from '@/icons/line'
import { ElMessage, ElMessageBox } from 'element-plus'
import { automationRequest, messageOf } from '@/api/pan-automation'
import { formatPanTime, panUtcDate } from '@/utils/pan-time'
const loading = ref(false), busy = ref(false), error = ref(''), keyInfo = ref<any>(null), issuing = ref(false), showSecret = ref(false), secret = ref(''), scopes = ref(['read', 'upload']), days = ref(90)
const scopeOptions = [{ value: 'read', label: '列表与下载' }, { value: 'upload', label: '上传' }, { value: 'delete', label: '删除' }, { value: 'pack', label: '打包' }]
const active = computed(() => keyInfo.value && !keyInfo.value.revokedAt && (panUtcDate(keyInfo.value.expiresAt)?.getTime() || 0) > Date.now())
const scopeLabels = (value: string) => value?.split(',').map(item => scopeOptions.find(option => option.value === item)?.label || item).join('、')
const endpoints = [{ method: 'GET', url: '/api/pan/files', description: '查询本人文件' }, { method: 'POST', url: '/api/pan/uploads', description: '创建分片会话 {name,size,maxOverageCents:0}' }, { method: 'GET', url: '/api/pan/uploads/{id}', description: '查询本人会话状态及已收分片' }, { method: 'DELETE', url: '/api/pan/uploads/{id}', description: '取消未完成上传，释放并发与预留空间' }, { method: 'PUT', url: '/api/pan/uploads/{id}/parts/{index}', description: '提交分片，序号从0开始' }, { method: 'POST', url: '/api/pan/uploads/{id}/complete', description: '完成上传并进入审核' }, { method: 'GET', url: '/api/pan/files/{id}/download', description: '受控下载，支持Range' }, { method: 'POST', url: '/api/pan/files/batch', description: '本人文件批量回收 {action:"trash",fileIds:[]}' }, { method: 'POST', url: '/pan/api?action=pack_download', description: '打包任务 {hashes:"文件ID,..."}' }]
const example = `curl -H 'Authorization: Bearer YOUR_API_KEY' '${location.origin}/api/pan/files?pageSize=10'`
const cancelExample = `curl -X DELETE -H 'Authorization: Bearer YOUR_API_KEY' '${location.origin}/api/pan/uploads/UPLOAD_ID'`
async function load() { loading.value = true; error.value = ''; try { keyInfo.value = (await automationRequest('GET', '/pan/api-key')).data } catch (failure) { error.value = messageOf(failure) } finally { loading.value = false } }
function openIssue() { scopes.value = ['read', 'upload']; days.value = 90; issuing.value = true }
async function issue() { if (busy.value) return; busy.value = true; try { const value = (await automationRequest('POST', '/pan/api-key', { scopes: scopes.value, days: days.value })).data; secret.value = value.apiKey; issuing.value = false; showSecret.value = true; await load() } catch (failure) { ElMessage.error(messageOf(failure)) } finally { busy.value = false } }
async function revoke() { try { await ElMessageBox.confirm('撤销后，使用此 Key 的脚本和下载任务将失去访问权限。', '撤销 API Key', { type: 'warning' }) } catch { return }; busy.value = true; try { await automationRequest('DELETE', '/pan/api-key'); ElMessage.success('Key已撤销'); await load() } catch (failure) { ElMessage.error(messageOf(failure)) } finally { busy.value = false } }
async function copy() { try { await navigator.clipboard.writeText(secret.value); ElMessage.success('Key已复制') } catch { ElMessage.error('复制失败，请显示后手动复制') } }
onMounted(load); onBeforeUnmount(() => { secret.value = '' })
</script>
<style scoped lang="scss">
.api-layout { display: grid; grid-template-columns: 340px minmax(0, 1fr); align-items: start; gap: var(--wy-gap); }
.key-card { position: sticky; top: 14px; }
.key-line { display: flex; align-items: center; gap: 10px; margin-bottom: 4px; padding: 12px 14px; border-radius: 12px; background: var(--wy-soft); }
.key-line code { flex: 1; min-width: 0; font-size: 13.5px; overflow-wrap: anywhere; }
.key-line .wy-icon { color: var(--wy-muted); }
.key-card .kv-list > div { align-items: baseline; }
.actions { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 14px; }
.actions .el-button { flex: 1; margin: 0; }
.docs { padding: 20px 24px 24px !important; }
.docs h2 { margin: 0 0 4px; }
.docs h3 { margin: 24px 0 2px; font-size: 14px; font-weight: 600; }
.docs p { margin: 6px 0; color: var(--wy-regular); font-size: 13.5px; line-height: 1.8; overflow-wrap: anywhere; }
.docs :is(p, li) code { padding: 1px 6px; border-radius: 6px; background: var(--wy-soft-strong); font-size: 12.5px; overflow-wrap: anywhere; }
.endpoints { margin: 12px 0 0; padding: 0; list-style: none; }
.endpoints li { display: grid; grid-template-columns: 62px minmax(0, 1.3fr) minmax(0, 1fr); align-items: center; gap: 4px 12px; padding: 10px 0; border-top: 1px solid var(--wy-line); font-size: 13px; }
.endpoints b { justify-self: start; padding: 2px 8px; border-radius: 6px; background: var(--wy-soft-strong); font-size: 11.5px; font-weight: 600; }
.endpoints b.is-post, .endpoints b.is-put { background: var(--wy-accent-soft); color: var(--wy-accent-ink); }
.endpoints b.is-delete { background: var(--el-color-danger-light-9); color: var(--wy-danger-ink); }
.endpoints li code { justify-self: start; background: transparent; padding: 0; }
.endpoints span { color: var(--wy-muted); }
pre { margin: 10px 0; padding: 14px 16px; overflow: auto; border-radius: 12px; background: var(--wy-soft); font-size: 12.5px; line-height: 1.7; }
.el-dialog .el-alert { margin-bottom: 16px; }
@media (max-width: 1000px) { .api-layout { grid-template-columns: minmax(0, 1fr); } .key-card { position: static; } }
@media (max-width: 700px) { .docs { padding: 16px !important; } .endpoints li { grid-template-columns: 62px minmax(0, 1fr); } .endpoints span { grid-column: 2; } }
</style>
