<template>
  <section class="public-share-page" v-loading="loading"><router-link class="back-link" to="/"><WyIcon :d="iLeft" />返回首页</router-link>
    <el-card v-if="!data && error" shadow="never" class="unavailable-card"><el-result icon="info" title="分享暂不可用" :sub-title="error"><template #extra><el-button @click="load">重新加载</el-button><router-link class="primary-link" to="/">返回首页</router-link></template></el-result></el-card>
    <template v-else-if="data"><el-card shadow="never" class="share-summary"><div class="share-heading"><span class="kind-tile"><WyIcon :d="iFolderOpen" /></span><div><h1>{{ data.share.title }}</h1><p>{{ data.share.fileCount }} 个文件<span>{{ sizeText(data.share.totalBytes) }}</span><span>{{ data.share.expiresAt ? `有效期至 ${expiryText(data.share.expiresAt)}` : '长期有效' }}</span></p></div></div><p v-if="data.share.description" class="share-description">{{ data.share.description }}</p><el-alert v-if="error" :title="error" type="warning" :closable="false" show-icon class="portal-notice" />
      <PanPurchase v-if="Number(data.share.priceCents) > 0" kind="share" :ref-id="code" @access="value => paidAllowed = value" />
      <el-form v-if="!data.unlocked" class="unlock-form" label-position="top" @submit.prevent="unlock"><el-form-item label="分享提取码"><div class="unlock-row"><el-input ref="codeInput" v-model="password" type="password" show-password maxlength="64" placeholder="请输入分享提取码" autocomplete="off" /><el-button type="primary" native-type="submit" :loading="unlocking">查看分享文件</el-button></div></el-form-item><p class="secondary">提取码授权仅适用于当前分享，有效期结束或分享设置改变后需重新验证。</p></el-form><div v-else class="share-controls"><el-checkbox :model-value="allSelected" :indeterminate="selected.length > 0 && !allSelected" @change="value => selectAll(!!value)">全选</el-checkbox><el-button type="primary" :disabled="!selected.length || selected.length > 50 || selectedBytes > 1024 ** 3 || (Number(data.share.priceCents) > 0 && !paidAllowed)" @click="openZip"><WyIcon :d="iDownload" /><span>打包下载{{ selected.length ? `（${selected.length}）` : '' }}</span></el-button><el-button @click="load"><WyIcon :d="iRefresh" /><span>刷新状态</span></el-button><span class="secondary">已选 {{ sizeText(selectedBytes) }}</span></div><p v-if="data.unlocked" class="secondary">打包最多 50 个文件、原始总量 1 GiB；文件自己的提取码仍需满足；免费分享不免除单文件购买要求。已购分享授权用于本页下载与打包，打开单文件或 Office 预览仍按该文件独立授权。任何文件失效时，打包会明确停止。</p><el-alert v-if="selected.length > 50 || selectedBytes > 1024 ** 3" title="所选文件超过单次打包限制，请减少选择。" type="warning" :closable="false" show-icon /></el-card>
      <el-card v-if="data.unlocked" shadow="never" class="share-files"><template #header><div class="section-heading"><h2>分享文件</h2><span>{{ data.files.length }} 项</span></div></template><el-empty v-if="!data.files.length" description="此分享没有可访问的文件" /><article v-for="file in data.files" :key="file.fileId" class="shared-file"><el-checkbox :model-value="selected.includes(file.fileId)" :aria-label="`选择 ${file.name}`" @change="value => select(file.fileId, !!value)" /><FileTile :name="file.name" :size="44" /><div class="public-file-copy"><router-link :to="`/f/${file.fileId}`" class="public-file-title">{{ file.name }}</router-link><p><span>{{ sizeText(file.size) }}</span><span>{{ file.extension.toUpperCase() || '文件' }}</span><el-tag v-if="file.passwordRequired" size="small" type="info">另有文件提取码</el-tag><el-tag v-if="file.priceCents > 0 && !(paidAllowed && Number(data.share.priceCents) > 0)" size="small" type="warning">需购买</el-tag></p></div><div class="file-actions"><router-link v-if="file.passwordRequired || (file.priceCents > 0 && !(paidAllowed && Number(data.share.priceCents) > 0))" :to="`/f/${file.fileId}`">{{ file.priceCents > 0 ? '查看购买要求' : '验证文件提取码' }}</router-link><button class="icon-btn" type="button" aria-label="下载" title="下载" :disabled="!!downloading" @click="download(file)"><WyIcon :d="iDownload" /></button></div></article></el-card>
    </template><PanZipDialog v-model="zipVisible" :file-ids="zipIds" :share-code="code" />
  </section>
</template>
<script setup lang="ts">
import FileTile from '@/components/FileTile.vue'
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { useRoute } from 'vue-router'
import { ElMessage, type InputInstance } from 'element-plus'
import WyIcon from '@/components/WyIcon.vue'
import { iDownload, iFolderOpen, iLeft, iRefresh } from '@/icons/line'
import PanZipDialog from '@/components/PanZipDialog/index.vue'
import PanPurchase from '@/components/PanPurchase/index.vue'
import { getPublicShare, ShareError, streamDownload, unlockShare, type PublicShareData, type PublicShareFile } from '@/api/pan-shares'
import { sizeText, type PortalSite } from './api'
import { formatPanTime } from '@/utils/pan-time'
defineProps<{ site?: PortalSite }>()
const route = useRoute(), code = computed(() => String(route.params.code || '')), data = ref<PublicShareData>(), loading = ref(false), error = ref(''), password = ref(''), unlocking = ref(false), codeInput = ref<InputInstance>(), downloading = ref(''), selected = ref<string[]>([]), zipVisible = ref(false), zipIds = ref<string[]>([])
const paidAllowed = ref(false)
const selectedBytes = computed(() => data.value?.files.filter(file => selected.value.includes(file.fileId)).reduce((sum, file) => sum + Number(file.size), 0) || 0)
const allSelected = computed(() => !!data.value?.files.length && selected.value.length === data.value.files.length)
const expiryText = (value: string) => formatPanTime(value)
const message = (cause: unknown) => cause instanceof Error ? cause.message : '访问失败，请稍后重试'
let revision = 0
function hiddenRobots() { document.querySelector('meta[name="robots"]')?.setAttribute('content', 'noindex, nofollow') }
async function load() {
  hiddenRobots(); const current = ++revision; loading.value = true; unlocking.value = false; error.value = ''; data.value = undefined; paidAllowed.value = false; selected.value = []; password.value = ''; document.title = '文件分享'
  // Historical BYPAN links used shorter alpha-numeric codes. The public API
  // applies the same 1..64 alpha-numeric bound, so do not reject those links
  // in the browser before the server can resolve them.
  if (!/^[A-Za-z0-9]{1,64}$/.test(code.value)) { error.value = '分享链接无效或已失效'; loading.value = false; return }
  const fragment = new URLSearchParams(location.hash.slice(1)).get('code') || ''; if (location.hash) history.replaceState(history.state, '', location.pathname + location.search)
  try { const result = await getPublicShare(code.value); if (current !== revision) return; data.value = result; document.title = result.share.title; if (!result.unlocked && fragment && [...fragment].length <= 64 && !/[\u0000-\u001f\u007f]/.test(fragment)) { password.value = fragment; await unlock() } } catch (cause) { if (current === revision) error.value = message(cause) } finally { if (current === revision) loading.value = false }
}
async function unlock() { if (unlocking.value || !password.value) { if (!password.value) error.value = '请输入分享提取码'; return } const current = revision; unlocking.value = true; error.value = ''; try { await unlockShare(code.value, password.value); password.value = ''; const result = await getPublicShare(code.value); if (current === revision) { data.value = result; ElMessage.success('提取码验证成功') } } catch (cause) { if (current === revision) { error.value = message(cause); codeInput.value?.focus() } } finally { if (current === revision) unlocking.value = false } }
function select(id: string, checked: boolean) { selected.value = checked ? [...new Set([...selected.value, id])] : selected.value.filter(value => value !== id) }
function selectAll(checked: boolean) { selected.value = checked ? data.value?.files.map(file => file.fileId) || [] : [] }
function openZip() { if (!selected.value.length || selected.value.length > 50 || selectedBytes.value > 1024 ** 3) return; if (Number(data.value?.share.priceCents) > 0 && !paidAllowed.value) { error.value = '请先购买此分享的访问授权'; return } zipIds.value = [...selected.value]; zipVisible.value = true }
async function download(file: PublicShareFile) { if (downloading.value) return; downloading.value = file.fileId; error.value = ''; try { await streamDownload(`/api/pan/public/shares/${encodeURIComponent(code.value)}/files/${file.fileId}/download`, file.name); ElMessage.success('下载已开始') } catch (cause) { error.value = cause instanceof ShareError && cause.status === 401 ? '分享或文件提取码尚未验证或已过期。请刷新分享；如文件另有提取码，请进入该文件完成验证后重试。' : message(cause) } finally { downloading.value = '' } }
watch(() => [route.params.code, route.hash], () => { zipVisible.value = false; void load() }, { immediate: true }); onBeforeUnmount(() => { ++revision; password.value = '' })
</script>
<style scoped>
.public-share-page { display: grid; gap: 14px; justify-items: stretch; }
.public-share-page > .back-link { justify-self: start; margin: 0; }
.share-heading { display: flex; align-items: center; gap: 16px; min-width: 0; }
.share-heading .kind-tile { --tile: 52px; }
.share-heading h1 { font-size: 20px; }
.share-heading > div { min-width: 0; }
.share-heading p { display: flex; flex-wrap: wrap; gap: 2px 14px; margin: 0; color: var(--wy-muted); font-size: 13.5px; }
.share-description { margin: 14px 0 0; white-space: pre-wrap; font-size: 14px; }
.portal-notice { margin: 16px 0 0; }
.unlock-form { margin-top: 20px; }
.share-controls { display: flex; flex-wrap: wrap; align-items: center; gap: 10px 14px; margin: 16px 0 10px; padding: 8px 8px 8px 14px; border-radius: 12px; background: var(--wy-soft); }
.share-controls .el-button + .el-button { margin-left: 0; }
.share-summary .secondary { margin: 0; }
.shared-file { display: flex; align-items: center; gap: 14px; padding: 12px 0; border-bottom: 1px solid var(--wy-line); }
.shared-file:first-of-type { padding-top: 0; }
.shared-file:last-child { padding-bottom: 0; border-bottom: 0; }
.shared-file > .el-checkbox { flex-shrink: 0; }
.public-file-copy { flex: 1; min-width: 0; }
.public-file-title { display: block; color: var(--wy-text); font-size: 14px; font-weight: 600; line-height: 1.5; overflow-wrap: anywhere; }
.public-file-copy p { display: flex; flex-wrap: wrap; align-items: center; gap: 2px 10px; margin: 0; color: var(--wy-muted); font-size: 12.5px; }
.file-actions { display: flex; flex-wrap: wrap; align-items: center; gap: 12px; font-size: 14px; }
@media (max-width: 680px) {
  .public-share-page { gap: 12px; }
  .share-heading .kind-tile { --tile: 48px; }
  .share-controls { padding: 12px; }
  .shared-file { flex-wrap: wrap; gap: 10px; }
  .public-file-copy { flex: 1 1 136px; }
  .file-actions { margin-left: auto; }
}
</style>
