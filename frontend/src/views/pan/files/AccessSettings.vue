<template>
  <el-dialog v-model="visible" append-to-body destroy-on-close width="min(500px, calc(100vw - 28px))"
    :title="batch ? '批量设置访问权限' : '上传默认设置'" :close-on-click-modal="false"
    :show-close="!busy" :close-on-press-escape="!busy" @closed="code = ''">
    <p class="note">{{ batch ? '仅修改选中的 ' + ids.length + ' 个文件，不影响上传默认设置。' : '适用于本账号新建的后台上传和离线下载，不修改已有文件。' }}</p>
    <el-form label-position="top" @submit.prevent="save">
      <el-form-item label="文件可见性">
        <el-select v-model="visibility" aria-label="文件可见性" :disabled="busy">
          <el-option v-if="batch" label="保持不变" value="keep" />
          <el-option label="公开展示" value="public" />
          <el-option label="仅链接访问" value="hidden" :disabled="locked" />
          <el-option label="仅自己可见" value="private" :disabled="locked" />
        </el-select>
        <span class="hint">{{ locked ? '当前免费存储仅支持公开展示。' : descriptions[visibility] }}</span>
      </el-form-item>
      <el-form-item label="提取码">
        <el-radio-group v-model="action" :disabled="busy">
          <el-radio v-if="batch || protectedDefault" value="keep">{{ batch ? '保持不变' : '沿用原码' }}</el-radio>
          <el-radio value="set">{{ batch ? '统一设置' : protectedDefault ? '更换' : '开启' }}</el-radio>
          <el-radio value="clear">关闭</el-radio>
        </el-radio-group>
        <el-input v-if="action === 'set'" v-model="code" type="password" show-password autocomplete="new-password"
          :disabled="busy" maxlength="32" placeholder="输入 4–32 个字符" aria-label="新提取码" />
        <span v-if="visibility === 'private'" class="hint">私密文件仅自己可见，提取码不会开放访问。</span>
        <span v-else-if="action === 'set'" class="hint">访问者必须输入提取码。请自行保存，设置后无法查看原码。</span>
      </el-form-item>
      <el-alert v-if="error" type="error" :closable="false" :title="error" />
    </el-form>
    <template #footer>
      <el-button :disabled="busy" @click="visible = false">取消</el-button>
      <el-button type="primary" :disabled="!valid" :loading="busy" @click="save">{{ batch ? '应用到 ' + ids.length + ' 个文件' : '保存默认设置' }}</el-button>
    </template>
  </el-dialog>
</template>
<script setup lang="ts">
import { computed, ref } from 'vue'
import { ElMessage } from 'element-plus'
import { saveFileAccess, type PanQuota } from '@/api/pan'

const emit = defineEmits(['saved'])
const visible = ref(false), busy = ref(false), locked = ref(false), protectedDefault = ref(false)
const ids = ref<string[]>([]), code = ref(''), error = ref('')
const descriptions = {
  keep: '每个文件保留原来的可见性。',
  public: '文件会在前台列表展示，下载仍受审核和提取码限制。',
  hidden: '不在前台列表展示，持有链接的人可以访问。',
  private: '不在前台列表展示，其他人不能通过文件链接访问。'
}
const visibility = ref<keyof typeof descriptions>('keep')
const action = ref<'keep'|'clear'|'set'>('keep')
const batch = computed(() => ids.value.length > 0)
const valid = computed(() => (visibility.value !== 'keep' || action.value !== 'keep') &&
  (action.value !== 'set' || (!!code.value.trim() && Array.from(code.value).length >= 4)))

function open(quota: PanQuota, selection: string[] = []) {
  ids.value = [...selection]
  locked.value = !batch.value && (!quota.paidEntitlement || quota.storagePool === 'free_local')
  protectedDefault.value = !!quota.uploadDefaults?.passwordRequired
  visibility.value = batch.value ? 'keep' : locked.value ? 'public' : quota.uploadDefaults?.visibility || 'public'
  action.value = batch.value || protectedDefault.value ? 'keep' : 'clear'
  code.value = error.value = ''
  visible.value = true
}
defineExpose({ open })
async function save() {
  if (!valid.value || busy.value) return
  busy.value = true
  error.value = ''
  try {
    await saveFileAccess({
      fileIds: batch.value ? ids.value : undefined,
      visibility: visibility.value === 'keep' ? undefined : visibility.value,
      codeAction: action.value, extractionCode: action.value === 'set' ? code.value : undefined
    })
    ElMessage.success(batch.value ? '已更新 ' + ids.value.length + ' 个文件' : '已保存上传默认设置')
    visible.value = false
    emit('saved')
  } catch (e) { error.value = e instanceof Error ? e.message : '保存失败' }
  finally { busy.value = false }
}
</script>
<style scoped>
.note, .hint { color: var(--el-text-color-secondary); line-height: 1.6; font-size: 13px; }
.note { margin: 0 0 18px; }
.hint { display: block; width: 100%; margin-top: 6px; }
.el-radio-group { width: 100%; }
.el-radio { margin-right: 18px; }
</style>
