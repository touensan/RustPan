<template>
  <el-dialog v-model="creating" append-to-body destroy-on-close title="添加离线任务"
    width="min(620px, calc(100vw - 24px))" top="6vh" :close-on-click-modal="false"
    :show-close="!submitting" :close-on-press-escape="!submitting" @closed="reset">
    <div class="offline-form">
      <label for="offline-links">文件地址</label>
      <el-input id="offline-links" v-model="links" :disabled="submitting" type="textarea" :autosize="{ minRows: 3, maxRows: 7 }"
        placeholder="https://example.com/file.zip&#10;https://example.com/book.pdf 我的资料.pdf" autocomplete="off" @input="updateRows" />
      <p class="hint">每行一个链接，空格后可填自定义文件名。不填则自动命名，重复链接只取第一行。</p>
      <p v-if="problem" class="error" role="alert">{{ problem }}</p>
      <template v-if="rows.length">
        <div class="heading"><strong>保存文件名</strong><span>自动识别，可直接修改</span></div>
        <div v-for="(row, index) in rows" :key="row.url" class="file">
          <div class="heading">
            <span class="source">第 {{ row.line + 1 }} 行 · {{ row.host }}</span>
            <el-button v-if="row.custom" link type="primary" :disabled="submitting" @click="restore(row)">恢复默认</el-button>
            <span v-else-if="row.pending">正在识别…</span>
            <span v-else-if="!row.suggested">下载时确认文件名</span>
          </div>
          <el-input :model-value="row.custom ? row.name : row.suggested" :disabled="submitting" maxlength="180"
            :aria-label="'保存文件名 ' + (index + 1)" placeholder="下载时自动命名，也可手动填写" @input="rename(row, $event)" />
          <p v-if="row.error" class="error" role="alert">{{ row.error }}</p>
        </div>
      </template>
      <p class="hint note">离线任务使用「我的文件」中的上传默认设置。默认不扣余额。</p>
      <el-collapse>
        <el-collapse-item title="超额空间费用（可选）" name="budget">
          <label>每个任务的费用上限（元）</label>
          <el-input-number v-model="maxOverageYuan" :disabled="submitting" :min="0" :max="10000" :precision="2" :step="1" controls-position="right" aria-label="每个任务的费用上限（元）" />
          <p class="hint">仅付费存储权益可用。0 表示不允许扣余额，实际费用以当前权益、余额和保存时用量为准。</p>
        </el-collapse-item>
      </el-collapse>
      <p v-if="budget > 0 && rows.length">本批最多扣费 ¥{{ (budget * rows.length / 100).toFixed(2) }}</p>
    </div>
    <template #footer>
      <el-button :disabled="submitting" @click="creating = false">取消</el-button>
      <el-button type="primary" :loading="submitting" :disabled="!canSubmit" @click="submit">
        {{ rows.length > 1 ? '加入队列（' + rows.length + '）' : '加入队列' }}
      </el-button>
    </template>
  </el-dialog>
</template>
<script setup lang="ts">
import { computed, onBeforeUnmount, reactive, ref } from 'vue'
import { ElMessage } from 'element-plus'
import { automationRequest, messageOf } from '@/api/pan-automation'

interface Item {
  url: string
  host: string
  line: number
  suggested: string
  pending: boolean
  custom: boolean
  name: string
  error: string
  key: string
  payload: string
  submittedName: string
}
const emit = defineEmits(['created'])
const creating = ref(false), submitting = ref(false), links = ref(''), problem = ref('')
const rows = ref<Item[]>([]), maxOverageYuan = ref(0)
const budget = computed(() => Math.round(Number(maxOverageYuan.value || 0) * 100))
const canSubmit = computed(() => rows.value.length > 0 && !problem.value && !rows.value.some(checkName) && Number.isSafeInteger(budget.value)
  && budget.value >= 0 && budget.value <= 1000000)
let timer: ReturnType<typeof setTimeout> | undefined

function reset() {
  clearTimeout(timer)
  rows.value = []
  links.value = problem.value = ''
  maxOverageYuan.value = 0
}
onBeforeUnmount(reset)
defineExpose({ open() { reset(); creating.value = true } })

function localName(url: URL) {
  const values = ['filename', 'file_name', 'name', 'file', 'download'].map(key => url.searchParams.get(key))
  try { values.push(decodeURIComponent(url.pathname.split('/').pop() || '')) } catch { /* use server result */ }
  return values.find(v => v && Array.from(v).length <= 180 && /^[^/\\]+[.][a-z0-9]{1,24}$/i.test(v)) || ''
}
async function inspect(row: Item) {
  try {
    const result = await automationRequest('POST', '/pan/offline/name', { url: row.url })
    if (result.data?.name) row.suggested = result.data.name
  } catch { /* A source may reject metadata requests. The worker checks the actual download. */ }
  finally { row.pending = false }
}
const inspecting = new Set<Item>()
function inspectNext() {
  if (!creating.value || submitting.value || timer) return
  for (const row of rows.value) {
    if (inspecting.size >= 3) break
    if (!row.pending || row.custom || inspecting.has(row)) continue
    inspecting.add(row)
    void inspect(row).finally(() => {
      inspecting.delete(row)
      inspectNext()
    })
  }
}
function checkName(row: Item) {
  const name = row.name.trim()
  if (name === '.' || name === '..' || /[/\\]/.test(name) || Array.from(name).length > 180) {
    return '请填写不含路径、最多 180 个字符的文件名。'
  }
  return ''
}
function updateRows(text: string) {
  clearTimeout(timer)
  problem.value = ''
  const previous = new Map(rows.value.map(row => [row.url, row]))
  const next = new Map<string, Item>()
  for (const [index, raw] of text.split(/\r?\n/).entries()) {
    if (!raw.trim()) continue
    try {
      const line = raw.trim()
      const address = line.split(/\s+/, 1)[0]
      const name = line.slice(address.length).trim()
      const url = new URL(address)
      url.hash = ''
      if (!/^https?:$/.test(url.protocol) || url.username || url.password || url.href.length > 4096) throw Error()
      if (next.has(url.href)) continue
      const row = previous.get(url.href) || reactive({
        url: url.href, host: url.host, line: index, suggested: localName(url), pending: true,
        custom: false, name: '', error: '', key: '', payload: '', submittedName: ''
      })
      row.line = index
      if (row.name !== name) {
        row.name = name
        row.custom = !!name
        row.error = checkName(row)
      }
      next.set(url.href, row)
    } catch { problem.value = '第 ' + (index + 1) + ' 行地址无效，请检查公网直链。' }
  }
  rows.value = [...next.values()]
  timer = setTimeout(() => {
    timer = undefined
    inspectNext()
  }, 400)
}
function rename(row: Item, name: string) {
  row.name = name
  row.custom = true
  row.error = checkName(row)
  const lines = links.value.split(/\r?\n/)
  const address = lines[row.line].trim().split(/\s+/, 1)[0]
  lines[row.line] = name.trim() ? address + ' ' + name.trim() : address
  links.value = lines.join('\n')
}
function restore(row: Item) {
  rename(row, '')
  row.custom = false
  inspectNext()
}
async function submit() {
  if (submitting.value || !canSubmit.value) return
  submitting.value = true
  const batch = rows.value.slice()
  const failed: Item[] = []
  const limit = budget.value
  try {
    for (const row of batch) {
      const name = row.custom ? row.name.trim() : ''
      const signature = JSON.stringify([name, limit])
      if (row.payload !== signature) {
        row.payload = signature
        row.key = crypto.randomUUID()
        row.submittedName = name || row.suggested
      }
      try {
        await automationRequest('POST', '/pan/offline', {
          url: row.url, name: row.submittedName, autoName: !name,
          requestKey: row.key, maxOverageCents: limit
        })
      } catch (failure) {
        row.error = messageOf(failure)
        failed.push(row)
      }
    }
    const count = batch.length - failed.length
    if (count) {
      emit('created')
      ElMessage.success(count + ' 个任务已加入队列' + (failed.length ? '，请检查剩余链接' : ''))
      rows.value = failed
      links.value = failed.map((row, index) => {
        row.line = index
        return row.url + (row.name.trim() ? ' ' + row.name.trim() : '')
      }).join('\n')
      if (!failed.length) creating.value = false
    }
  } finally { submitting.value = false; inspectNext() }
}
</script>
<style scoped>
.offline-form { max-height: 65dvh; overflow-y: auto; padding: 2px 6px 2px 2px; }
label, strong { color: var(--el-text-color-primary); font-size: 14px; font-weight: 600; }
label { display: block; margin-bottom: 8px; }
.hint, .heading, .error { margin: 6px 0; color: var(--el-text-color-secondary); font-size: 13px; line-height: 1.5; }
.heading { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
.hint + .heading, .note { margin-top: 16px; }
.source { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; flex: 1; }
.file + .file { margin-top: 12px; }
.error { color: var(--el-color-danger); overflow-wrap: anywhere; }
</style>
