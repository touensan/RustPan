<template>
  <main class="app-container support-view">
    <header class="page-heading"><div><h1>只读模拟查看</h1><p>{{ session?.userName || '用户视图' }}<template v-if="session"> · ID {{ session.userId }}</template></p></div><div class="header-actions"><el-tag v-if="session" type="warning">剩余 {{ countdown }}</el-tag><el-button :loading="closing" @click="close">结束模拟</el-button></div></header>
    <el-alert title="当前窗口仅用于查看文件与下载，不允许修改用户资料、文件、交易或凭据。" type="info" :closable="false" show-icon />
    <el-alert v-if="error" :title="error" type="warning" :closable="false" show-icon />
    <template v-if="session">
      <section v-if="profile || quota" class="stat-strip" aria-label="用户概况"><div><span>用户</span><strong>{{ profile?.nickName || profile?.userName || session.userName }}</strong><small>{{ profile?.email || '未绑定邮箱' }}</small></div><div v-if="quota"><span>用户组</span><strong>{{ quota.groupName }}</strong><small>上传中 {{ formatFileSize(quota.reservedBytes) }}</small></div><div v-if="quota"><span>已用空间</span><strong>{{ formatFileSize(quota.usedBytes) }}</strong><small>共 {{ Number(quota.storageBytes) === 0 ? '不限' : formatFileSize(quota.storageBytes) }}</small></div></section>
      <section class="list-card">
        <form class="list-tools" @submit.prevent><el-input v-model="keyword" class="tools-search" placeholder="搜索此用户的文件" aria-label="文件名称" clearable enterkeyhint="search" @keyup.enter="search" @clear="search"><template #prefix><WyIcon :d="iSearch" /></template></el-input><div class="tools-end"><span class="tools-note">共 {{ total }} 个文件</span><button class="icon-btn" type="button" aria-label="刷新" title="刷新" :disabled="loading" @click="load"><WyIcon :d="iRefresh" /></button></div></form>
        <div v-loading="loading" class="row-list"><el-empty v-if="!files.length" description="没有可显示的文件" :image-size="72" /><article v-for="file in files" :key="file.fileId" class="row-item"><FileTile :name="file.name" :size="42" /><div class="row-main"><strong :title="file.name">{{ file.name }}</strong><p>{{ formatFileSize(file.byteSize) }} · {{ formatPanTime(file.createdAt, false) }}</p></div><el-tag size="small" :type="fileStatus(file).type">{{ fileStatus(file).label }}</el-tag><button class="icon-btn" type="button" :aria-label="`下载 ${file.name}`" title="下载" :disabled="!mayDownload(file) || downloading === file.fileId" @click="download(file)"><WyIcon :d="iDownload" /></button></article></div>
        <div v-if="total > 10" class="pagination"><el-pagination v-model:current-page="page" hide-on-single-page :page-size="10" :total="total" :pager-count="5" layout="prev, pager, next" @current-change="load" /></div>
      </section>
    </template>
    <section v-else class="list-card"><el-empty description="只读授权已结束，请从管理员页面重新发起。" /></section>
  </main>
</template>
<script setup lang="ts">
import FileTile from '@/components/FileTile.vue'
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { ElMessage } from 'element-plus'
import WyIcon from '@/components/WyIcon.vue'
import { iDownload, iRefresh, iSearch } from '@/icons/line'
import { fileStatus, formatFileSize, mayDownload, type PanFile, type PanQuota } from '@/api/pan'
import { formatPanTime } from '@/utils/pan-time'
const storageKey = 'rustpan.operations.view'
type Session = { token: string; expiresAt: number; userId: number; userName: string }
const session = ref<Session>(), profile = ref<{ nickName?: string; userName?: string; email?: string }>(), quota = ref<PanQuota>(), files = ref<PanFile[]>([]), loading = ref(false), error = ref(''), now = ref(Date.now()), keyword = ref(''), page = ref(1), total = ref(0), downloading = ref(''), closing = ref(false)
const countdown = computed(() => { const left = Math.max(0, Math.ceil(((session.value?.expiresAt || 0) - now.value) / 1000)); return `${Math.floor(left / 60)}:${String(left % 60).padStart(2, '0')}` })
let timer: ReturnType<typeof setInterval> | undefined, revision = 0
const controllers = new Set<AbortController>()
function end(message = '只读授权已结束') { ++revision; controllers.forEach(controller => controller.abort()); controllers.clear(); sessionStorage.removeItem(storageKey); session.value = undefined; profile.value = undefined; quota.value = undefined; files.value = []; loading.value = false; error.value = message; clearInterval(timer) }
async function request(path: string, method = 'GET', body?: unknown) {
  if (!session.value || session.value.expiresAt <= Date.now()) { end(); throw new Error('只读授权已结束') }
  const controller = new AbortController(); controllers.add(controller); const timeout = setTimeout(() => controller.abort(), 30000)
  try { const response = await fetch('/api/' + path, { method, credentials: 'omit', signal: controller.signal, headers: { Authorization: `Bearer ${session.value.token}`, 'Content-Type': 'application/json' }, ...(body === undefined ? {} : { body: JSON.stringify(body) }) }); const result = await response.json().catch(() => null); if (response.status === 401) end('只读授权已过期或被撤销'); if (!response.ok || result?.code !== 200) throw new Error(result?.msg || '无法读取用户数据'); return result } finally { clearTimeout(timeout); controllers.delete(controller) }
}
async function load() { if (!session.value) return; const current = ++revision; loading.value = true; error.value = ''; try { const result = await request(`pan/files?${new URLSearchParams({ pageNum: String(page.value), pageSize: '10', keyword: keyword.value })}`); if (current === revision) { files.value = result.data.rows; total.value = Number(result.data.total) } } catch (failure) { if (current === revision) error.value = failure instanceof Error ? failure.message : '读取失败，请刷新重试' } finally { if (current === revision) loading.value = false } }
function search() { page.value = 1; void load() }
async function download(file: PanFile) { if (!session.value || downloading.value || !mayDownload(file)) return; downloading.value = file.fileId; try { const result = await request(`pan/files/${file.fileId}/stream-token`, 'POST', { purpose: 'download' }); if (!session.value) return; const url = new URL(result.data.url, location.origin); if (url.origin !== location.origin || !/^\/d\/[a-f0-9]{32,64}$/.test(url.pathname)) throw new Error('下载授权地址无效'); const link = document.createElement('a'); link.href = url.href; link.download = file.name; link.referrerPolicy = 'no-referrer'; document.body.appendChild(link); link.click(); link.remove(); ElMessage.success('下载已开始') } catch (failure) { error.value = failure instanceof Error ? failure.message : '下载失败' } finally { downloading.value = '' } }
async function close() { if (closing.value) return; closing.value = true; const token = session.value?.token; end(); try { if (token) await fetch('/api/logout', { method: 'POST', credentials: 'omit', headers: { Authorization: `Bearer ${token}` }, signal: AbortSignal.timeout(5000) }) } catch { /* The local view has already been cleared; the short server deadline still applies. */ } finally { window.close(); closing.value = false } }
onMounted(async () => {
  document.title = '只读模拟查看 · RustPan'
  try { const value = JSON.parse(sessionStorage.getItem(storageKey) || 'null'); if (!value || !/^[a-f0-9]{64}$/.test(value.token) || !Number.isInteger(value.userId) || value.expiresAt <= Date.now() || value.expiresAt > Date.now() + 301000) { end(); return } session.value = value; now.value = Date.now(); timer = setInterval(() => { now.value = Date.now(); if (session.value && session.value.expiresAt <= now.value) end() }, 1000); const info = await request('getInfo'); if (Number(info.user?.userId) !== value.userId) { end('只读授权身份不匹配，请重新发起'); return } profile.value = info.user; const data = await request('pan/quota'); if (!session.value) return; quota.value = data.data; await load() } catch (failure) { end(failure instanceof Error ? failure.message : '只读授权无效') }
})
onBeforeUnmount(() => { ++revision; controllers.forEach(controller => controller.abort()); clearInterval(timer); session.value = undefined })
</script>
<style scoped>
.support-view { max-width: 1040px !important; }
.page-heading, .header-actions { display: flex; align-items: center; gap: 12px; }
.page-heading { flex-wrap: wrap; justify-content: space-between; }
</style>
