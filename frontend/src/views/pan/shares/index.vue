<template>
  <div class="app-container shares-page">
    <header class="page-heading"><div><h1>{{ management ? '分享管理' : '我的分享' }}</h1><p>{{ management ? '管理权限范围内的分享，文件自身的访问限制始终有效。' : '把一组文件整理为一个链接，设置提取码与有效期。' }}</p></div><el-button v-if="!management && canCreate" type="primary" @click="openEditor()"><WyIcon :d="iPlus" /><span>创建分享</span></el-button></header>
    <el-alert v-if="error" :title="error" type="error" :closable="false" show-icon />
    <section class="list-card has-phone-list">
      <form class="list-tools" @submit.prevent>
        <el-input v-model="keyword" class="tools-search" placeholder="搜索分享名称" aria-label="分享名称" clearable enterkeyhint="search" @keyup.enter="search" @clear="search"><template #prefix><WyIcon :d="iSearch" /></template></el-input>
        <div class="wy-seg" role="group" aria-label="访问状态"><button v-for="item in statusTabs" :key="item.value" type="button" :class="{ 'is-active': status === item.value }" :aria-pressed="status === item.value" @click="pickStatus(item.value)">{{ item.label }}</button></div>
        <div class="tools-end"><button class="icon-btn" type="button" aria-label="刷新" title="刷新" :disabled="loading" @click="load"><WyIcon :d="iRefresh" /></button></div>
      </form>
      <el-table v-loading="loading" :data="shares" row-key="shareId">
        <el-table-column label="分享名称" min-width="260"><template #default="{ row }"><div class="cell-media"><span class="file-tile share-tile" aria-hidden="true"><WyIcon :d="iFolder" /></span><div class="cell-two"><strong :title="row.title">{{ row.title }}</strong><small>{{ row.description || (management ? `用户 ${row.userId}` : `创建于 ${dateText(row.createdAt)}`) }}</small></div></div></template></el-table-column>
        <el-table-column label="内容" min-width="150"><template #default="{ row }"><div class="cell-two"><span>{{ row.fileCount }} 个文件</span><small>{{ formatFileSize(row.totalBytes) }}</small></div></template></el-table-column>
        <el-table-column label="提取码" width="100"><template #default="{ row }"><span class="cell-muted">{{ row.passwordRequired ? '需要' : '无需' }}</span></template></el-table-column>
        <el-table-column label="状态" width="118"><template #default="{ row }"><el-tag size="small" :type="shareState(row).type">{{ shareState(row).label }}</el-tag></template></el-table-column>
        <el-table-column label="有效期" min-width="150"><template #default="{ row }"><span class="cell-muted">{{ row.expiresAt ? `至 ${dateText(row.expiresAt)}` : '长期有效' }}</span></template></el-table-column>
        <el-table-column label="操作" width="128" align="right"><template #default="{ row }"><div class="cell-actions"><button class="icon-btn" type="button" aria-label="复制链接" title="复制链接" :disabled="!isOpen(row)" @click="copy(row)"><WyIcon :d="iCopy" /></button><a v-if="isOpen(row)" :href="`/s/${encodeURIComponent(row.code)}`" target="_blank" rel="noopener noreferrer" class="icon-btn" aria-label="打开分享" title="打开分享"><WyIcon :d="iEye" /></a><RowMenu :items="rowItems(row)" :disabled="busyId === row.shareId" :label="`${row.title} 的更多操作`" @select="key => rowCommand(row, key)" /></div></template></el-table-column>
        <template #empty><el-empty :description="error ? '加载失败，请重试' : '还没有符合条件的分享'" :image-size="72" /></template>
      </el-table>
      <div v-loading="loading" class="phone-list row-list">
        <el-empty v-if="!shares.length" :description="error ? '加载失败，请重试' : '还没有符合条件的分享'" :image-size="72" />
        <article v-for="share in shares" :key="share.shareId" class="row-item is-top">
          <span class="file-tile share-tile" aria-hidden="true"><WyIcon :d="iFolder" /></span>
          <div class="row-main"><strong>{{ share.title }}</strong><p>{{ share.fileCount }} 个文件 · {{ formatFileSize(share.totalBytes) }}<template v-if="share.passwordRequired"> · 需要提取码</template><template v-if="management"> · 用户 {{ share.userId }}</template></p><p>{{ share.expiresAt ? `有效期至 ${dateText(share.expiresAt)}` : '长期有效' }}</p><div class="share-foot"><el-tag size="small" :type="shareState(share).type">{{ shareState(share).label }}</el-tag><el-button v-if="isOpen(share)" link type="primary" @click="copy(share)">复制链接</el-button></div></div>
          <RowMenu :items="phoneItems(share)" :disabled="busyId === share.shareId" :label="`${share.title} 的更多操作`" @select="key => rowCommand(share, key)" />
        </article>
      </div>
      <div v-if="total" class="pagination"><span class="secondary">共 {{ total }} 个分享</span><el-select v-model="pageSize" aria-label="每页分享数量" @change="search"><el-option v-for="size in [5,10,20,50,100,200]" :key="size" :value="size" :label="`${size} 条/页`" /></el-select><el-pagination v-model:current-page="page" hide-on-single-page :page-size="pageSize" :total="total" :pager-count="5" layout="prev, pager, next, jumper" @current-change="load" /></div>
    </section>
    <ShareEditor v-model="editorVisible" :share="editing" :management="management" @saved="load" />
  </div>
</template>
<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRoute } from 'vue-router'
import { ElMessage, ElMessageBox } from 'element-plus'
import WyIcon from '@/components/WyIcon.vue'
import RowMenu, { type RowMenuItem } from '@/components/RowMenu.vue'
import { iCopy, iEye, iFolder, iLock, iPlus, iRefresh, iRename, iRestore, iSearch, iTrash } from '@/icons/line'
import auth from '@/plugins/auth'
import useUserStore from '@/store/modules/user'
import { formatFileSize } from '@/api/pan'
import { deleteShare, getShare, getShares, saveShare, shareDate, type PanShare } from '@/api/pan-shares'
import { formatPanTime } from '@/utils/pan-time'
import ShareEditor from './ShareEditor.vue'
const route = useRoute(), user = useUserStore(), management = computed(() => route.path.startsWith('/manage/')), canCreate = computed(() => auth.hasPermi('pan:share:create'))
const shares = ref<PanShare[]>([]), keyword = ref(''), status = ref(''), page = ref(1), pageSize = ref(10), total = ref(0), loading = ref(false), error = ref(''), busyId = ref<number>(), editorVisible = ref(false), editing = ref<PanShare>()
const message = (cause: unknown) => cause instanceof Error ? cause.message : '操作失败，请重试'
const dateText = (value: string) => formatPanTime(value)
const allowed = (action: string, share: PanShare) => auth.hasPermi(`${String(share.userId) === String(user.id) ? 'pan:share' : 'pan:manage:share'}:${action}`)
const shareState = (share: PanShare): { label: string; type: 'success' | 'info' | 'warning' } => share.status === 'paused' ? { label: '已暂停', type: 'warning' } : share.expiresAt && shareDate(share.expiresAt).getTime() <= Date.now() ? { label: '已过期', type: 'info' } : { label: '允许访问', type: 'success' }
const isOpen = (share: PanShare) => shareState(share).label === '允许访问'
const statusTabs = [{ label: '全部', value: '' }, { label: '允许访问', value: 'active' }, { label: '已暂停', value: 'paused' }]
function pickStatus(value: string) { if (status.value === value) return; status.value = value; search() }
const rowItems = (share: PanShare): RowMenuItem[] => [
  ...(allowed('edit', share) ? [{ key: 'edit', label: '编辑分享', icon: iRename }, share.status === 'paused' ? { key: 'toggle', label: '恢复访问', icon: iRestore } : { key: 'toggle', label: '暂停访问', icon: iLock }] : []),
  ...(allowed('delete', share) ? [{ key: 'delete', label: '删除分享', icon: iTrash, danger: true, divided: true }] : [])
]
const phoneItems = (share: PanShare): RowMenuItem[] => [...(isOpen(share) ? [{ key: 'visit', label: '打开分享', icon: iEye }] : []), ...rowItems(share)]
function rowCommand(share: PanShare, key: string) {
  if (key === 'visit') window.open(`/s/${encodeURIComponent(share.code)}`, '_blank', 'noopener,noreferrer')
  else if (key === 'edit') openEditor(share)
  else if (key === 'toggle') void toggle(share)
  else if (key === 'delete') void remove(share)
}
let revision = 0
async function load() { const current = ++revision; loading.value = true; error.value = ''; try { const data = await getShares({ pageNum: page.value, pageSize: pageSize.value, keyword: keyword.value, status: status.value, ...(management.value ? { scope: 'all' as const } : {}) }); if (current === revision) { shares.value = data.rows; total.value = Number(data.total); if (!data.rows.length && total.value > 0 && page.value > 1) { page.value = Math.max(1, Math.ceil(total.value / pageSize.value)); void load() } } } catch (cause) { if (current === revision) { error.value = message(cause); shares.value = [] } } finally { if (current === revision) loading.value = false } }
function search() { page.value = 1; void load() }
function reset() { keyword.value = ''; status.value = ''; search() }
function openEditor(share?: PanShare) { editing.value = share; editorVisible.value = true }
async function copy(share: PanShare) { try { await navigator.clipboard.writeText(new URL(`/s/${encodeURIComponent(share.code)}`, location.origin).href); ElMessage.success('分享链接已复制') } catch { ElMessage.error('复制失败，请打开分享后复制浏览器地址') } }
async function toggle(share: PanShare) {
  if (busyId.value) return
  if (share.status !== 'paused') { try { await ElMessageBox.confirm('暂停后，分享页面和基于此分享生成的压缩包将停止访问。', '暂停分享', { confirmButtonText: '暂停分享', cancelButtonText: '取消', type: 'warning' }) } catch { return } }
  busyId.value = share.shareId
  try { const data = await getShare(String(share.shareId)); await saveShare(String(share.shareId), { title: data.title, description: data.description, fileIds: data.fileIds, expiresAt: data.expiresAt, status: share.status === 'paused' ? 'active' : 'paused' }); ElMessage.success(share.status === 'paused' ? '分享已恢复' : '分享已暂停'); await load() } catch (cause) { ElMessage.error(message(cause)) } finally { busyId.value = undefined }
}
async function remove(share: PanShare) { if (busyId.value) return; try { await ElMessageBox.confirm(`删除“${share.title}”后，分享链接和对应压缩包将失效，原文件保留。`, '删除分享', { confirmButtonText: '删除分享', cancelButtonText: '取消', type: 'warning' }) } catch { return } busyId.value = share.shareId; try { await deleteShare(String(share.shareId)); ElMessage.success('分享已删除'); await load() } catch (cause) { ElMessage.error(message(cause)) } finally { busyId.value = undefined } }
watch(management, reset); onMounted(load); onBeforeUnmount(() => { ++revision })
</script>
<style scoped>
.page-heading { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
.page-heading > .el-button { flex: 0 0 auto; }
.share-tile { --tile: 40px; }
.share-tile .wy-icon { font-size: 21px; }
.share-foot { display: flex; align-items: center; gap: 14px; margin-top: 8px; }
@media (max-width: 700px) { .share-tile { --tile: 42px; } .row-item > :deep(.el-dropdown) { margin: 4px -8px 0 0; } }
</style>
