<template>
  <el-dialog :model-value="modelValue" title="文件外链设置" width="min(560px, calc(100vw - 28px))" :close-on-click-modal="!saving" @update:model-value="emit('update:modelValue', $event)" @closed="clearSensitive">
    <div v-loading="loading">
      <p class="link-name">{{ file?.name }}</p>
      <el-alert v-if="error" :title="error" type="error" :closable="false"><el-button link @click="load">重新加载</el-button></el-alert>
      <el-alert v-if="file && !mayDownload(file)" title="文件仍在检测或复核中，外链暂不可访问。" type="warning" :closable="false" class="link-notice" />
      <el-form v-if="info" label-position="top" @submit.prevent="save">
        <el-alert v-if="info.visibilityLocked" title="免费存储的文件固定公开展示；付费存储用户才可选择其他可见范围。" type="info" :closable="false" class="link-notice" />
        <el-form-item label="可见范围"><el-select v-model="visibility" :disabled="info.visibilityLocked"><el-option label="私密：仅自己可访问" value="private" /><el-option label="公开：在首页列出，有链接即可访问" value="public" /><el-option label="仅链接：不在首页列出" value="hidden" /><el-option label="暂停：停止外链访问" value="paused" /></el-select></el-form-item>
        <el-form-item label="提取码"><el-radio-group v-model="codeAction" class="code-options"><el-radio value="keep">{{ info.passwordRequired ? '保留当前提取码' : '不设置提取码' }}</el-radio><el-radio value="replace">{{ info.passwordRequired ? '更新提取码' : '设置提取码' }}</el-radio><el-radio v-if="info.passwordRequired" value="clear">清除提取码</el-radio></el-radio-group></el-form-item>
        <el-form-item v-if="codeAction === 'replace'" label="新提取码"><el-input v-model="code" maxlength="32" placeholder="4–32 个字符" type="password" show-password autocomplete="new-password" /></el-form-item>
        <p class="link-note">保存设置后，之前的临时下载授权和提取码验证会失效。已设置的提取码不会回显。</p>
        <template v-if="accessible">
          <el-form-item v-if="onlineUrl" label="文件在线链接"><el-input :model-value="onlineUrl" readonly /><div class="copy-actions"><el-button :icon="CopyDocument" @click="copyUrl(onlineUrl, '在线链接')">复制在线链接</el-button><el-button :icon="View" @click="openUrl(onlineUrl)">打开在线文件</el-button></div></el-form-item>
          <el-form-item v-if="downloadUrl" label="文件下载链接"><el-input :model-value="downloadUrl" readonly /><div class="copy-actions"><el-button :icon="CopyDocument" @click="copyUrl(downloadUrl, '下载链接')">复制下载链接</el-button></div></el-form-item>
          <el-form-item label="文件详情页链接"><el-input :model-value="detailUrl" readonly /><div class="copy-actions"><el-button :icon="CopyDocument" @click="copyUrl(detailUrl, '详情页链接')">复制详情页链接</el-button><el-button :icon="View" @click="openUrl(detailUrl)">打开详情页</el-button><el-button v-if="savedCode" @click="copyDetailWithCode">复制详情页与提取码</el-button></div></el-form-item>
        </template>
        <el-alert v-else :title="!file || !mayDownload(file) ? '检测通过后可复制可用外链。' : '保存为公开或仅链接后，可复制外链。'" type="info" :closable="false" />
      </el-form>
    </div>
    <template #footer><el-button :disabled="saving" @click="emit('update:modelValue', false)">关闭</el-button><el-button v-if="info" type="primary" :loading="saving" @click="save">保存外链设置</el-button></template>
  </el-dialog>
</template>
<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { ElMessage } from 'element-plus'
import { CopyDocument, View } from '@element-plus/icons-vue'
import { onlineMediaKind } from '@/utils/pan-media'
import { getPanFileLink, savePanFileLink, mayDownload, type PanFile, type PanFileLink } from '@/api/pan'
const props = defineProps<{ modelValue: boolean; file: PanFile | null }>()
const emit = defineEmits<{ 'update:modelValue': [value: boolean]; saved: [] }>()
const info = ref<PanFileLink>(), visibility = ref<PanFileLink['visibility']>('private'), loading = ref(false), saving = ref(false), error = ref('')
const codeAction = ref<'keep' | 'replace' | 'clear'>('keep'), code = ref(''), savedCode = ref('')
const accessible = computed(() => props.file && mayDownload(props.file) && info.value && ['public', 'hidden'].includes(info.value.visibility))
const detailUrl = computed(() => info.value?.url || '')
function contentUrl(path: 'v' | 'd') {
  if (!accessible.value || !info.value?.url || !props.file?.fileId || info.value.passwordRequired || info.value.priceCents > 0) return ''
  try { return new URL(`/${path}/${encodeURIComponent(props.file.fileId)}`, info.value.url).toString() } catch { return '' }
}
const onlineUrl = computed(() => props.file && onlineMediaKind(props.file.extension) ? contentUrl('v') : '')
const downloadUrl = computed(() => contentUrl('d'))
const message = (failure: unknown) => failure instanceof Error ? failure.message : '操作失败，请重试'
async function load() { if (!props.file) return; loading.value = true; error.value = ''; info.value = undefined; try { info.value = await getPanFileLink(props.file.fileId); visibility.value = info.value.visibility } catch (failure) { error.value = message(failure) } finally { loading.value = false } }
function clearSensitive() { code.value = ''; savedCode.value = ''; codeAction.value = 'keep'; info.value = undefined; error.value = '' }
async function save() {
  if (!props.file || !info.value || saving.value) return
  if (codeAction.value === 'replace' && ([...code.value].length < 4 || [...code.value].length > 32 || /[\x00-\x1f\x7f]/.test(code.value))) { ElMessage.warning('提取码需 4–32 个字符，不能含控制字符'); return }
  saving.value = true
  try { await savePanFileLink(props.file.fileId, { visibility: visibility.value, ...(codeAction.value === 'replace' ? { extractionCode: code.value } : codeAction.value === 'clear' ? { clearCode: true } : {}) }); if (codeAction.value === 'replace') savedCode.value = code.value; if (codeAction.value === 'clear') savedCode.value = ''; code.value = ''; codeAction.value = 'keep'; await load(); emit('saved'); ElMessage.success('外链设置已保存') } catch (failure) { ElMessage.error(message(failure)) } finally { saving.value = false }
}
async function copyUrl(value: string, label: string) {
  if (!accessible.value || !value) return
  try {
    if (navigator.clipboard) await navigator.clipboard.writeText(value)
    else { const input = document.createElement('textarea'); input.value = value; input.style.position = 'fixed'; input.style.opacity = '0'; document.body.appendChild(input); input.select(); const ok = document.execCommand('copy'); input.remove(); if (!ok) throw new Error('复制失败，请手动选择链接复制') }
    ElMessage.success(`${label}已复制`)
  } catch (failure) { ElMessage.error(message(failure)) }
}
function copyDetailWithCode() { void copyUrl(`${detailUrl.value}\n提取码：${savedCode.value}`, '详情页与提取码') }
function openUrl(value: string) { if (accessible.value && value) window.open(value, '_blank', 'noopener,noreferrer') }
watch(() => props.modelValue, value => { if (value) { clearSensitive(); void load() } })
</script>
<style scoped>
.link-name { overflow-wrap: anywhere; font-weight: 600; margin-top: 0; }
.link-notice { margin-bottom: 18px; }
.link-note { color: var(--el-text-color-secondary); font-size: 13px; line-height: 1.7; }
.code-options { display: flex; flex-wrap: wrap; }
.copy-actions { display: flex; gap: 8px; flex-wrap: wrap; margin-top: 12px; }
</style>
