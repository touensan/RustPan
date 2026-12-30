<template>
  <div class="generator-editor" v-loading="loading">
    <el-alert title="Rust 单表模板" description="生成 SQLx 模型、分页查询和元数据 ZIP。字段选择、JSON 名称、说明及顺序会保存；物理类型来自数据库。" type="info" :closable="false" />
    <el-alert v-if="error" :title="error" type="error" show-icon :closable="false" />
    <el-card v-if="info.tableId" shadow="never">
      <el-tabs v-model="activeName">
        <el-tab-pane label="基本信息" name="basic"><basic-info-form ref="basicInfo" :info="info" /></el-tab-pane>
        <el-tab-pane label="字段信息" name="columns">
          <p class="field-help">选中的字段进入模型和查询；密码、密钥和授权字段始终排除。列名和 Rust 类型不会被元数据编辑改变。</p>
          <el-table :data="columns" row-key="columnName" class="desktop-columns" max-height="560">
            <el-table-column label="生成" width="65"><template #default="{ row }"><el-checkbox v-model="row.isList" true-value="1" false-value="0" :disabled="row.protected" :aria-label="`生成 ${row.columnName}`" /></template></el-table-column>
            <el-table-column label="数据库字段" min-width="160"><template #default="{ row }"><strong>{{ row.columnName }}</strong><div class="muted">{{ row.columnType }} · {{ row.javaType }}</div><el-tag v-if="row.isPk === '1'" size="small">主键</el-tag><el-tag v-if="row.protected" size="small" type="warning">敏感字段</el-tag></template></el-table-column>
            <el-table-column label="JSON 名称" min-width="150"><template #default="{ row }"><el-input v-model="row.javaField" maxlength="64" :disabled="row.protected" :aria-label="`${row.columnName} 的 JSON 名称`" /></template></el-table-column>
            <el-table-column label="字段说明" min-width="200"><template #default="{ row }"><el-input v-model="row.columnComment" maxlength="255" :aria-label="`${row.columnName} 的说明`" /></template></el-table-column>
            <el-table-column label="顺序" width="110"><template #default="{ $index }"><el-button link :disabled="$index === 0" @click="move($index, -1)" aria-label="上移">上移</el-button><el-button link :disabled="$index === columns.length - 1" @click="move($index, 1)" aria-label="下移">下移</el-button></template></el-table-column>
          </el-table>
          <div class="mobile-columns">
            <div v-for="(row, index) in columns" :key="row.columnName" class="field-card">
              <div class="field-title"><strong>{{ row.columnName }}</strong><el-checkbox v-model="row.isList" true-value="1" false-value="0" :disabled="row.protected">生成</el-checkbox></div>
              <div class="muted">{{ row.columnType }} · {{ row.javaType }}{{ row.protected ? ' · 敏感字段' : '' }}</div>
              <label>JSON 名称<el-input v-model="row.javaField" maxlength="64" :disabled="row.protected" /></label>
              <label>字段说明<el-input v-model="row.columnComment" maxlength="255" /></label>
              <el-button link :disabled="index === 0" @click="move(index, -1)">上移</el-button><el-button link :disabled="index === columns.length - 1" @click="move(index, 1)">下移</el-button>
            </div>
          </div>
          <el-empty v-if="!columns.length" description="暂无字段，请先同步数据库" />
        </el-tab-pane>
        <el-tab-pane label="生成信息" name="generation"><gen-info-form ref="genInfo" :info="info" /></el-tab-pane>
      </el-tabs>
      <div class="actions"><el-button type="primary" :loading="saving" @click="save">保存配置</el-button><el-button :disabled="saving" @click="close">返回</el-button></div>
    </el-card>
    <el-button v-if="error && !loading" @click="load">重新加载</el-button>
  </div>
</template>
<script setup lang="ts" name="GenEdit">
import { getGenTable, updateGenTable } from '@/api/tool/gen'
import BasicInfoForm from './basicInfoForm.vue'
import GenInfoForm from './genInfoForm.vue'
const route = useRoute()
const { proxy } = getCurrentInstance()!
const activeName = ref('columns')
const loading = ref(false)
const saving = ref(false)
const error = ref('')
const info = ref<Record<string, any>>({})
const columns = ref<any[]>([])
const basicInfo = ref<any>()
const genInfo = ref<any>()
function close() { proxy!.$tab.closeOpenPage({ path: '/tool/gen', query: { t: Date.now(), pageNum: route.query.pageNum } }) }
function move(index: number, delta: number) { const row = columns.value.splice(index, 1)[0]; columns.value.splice(index + delta, 0, row) }
async function load() {
  loading.value = true; error.value = ''
  try { const response = await getGenTable(Number(route.params.tableId)); info.value = response.data.info; columns.value = response.data.rows }
  catch (e: any) { error.value = e?.message || '读取生成配置失败' }
  finally { loading.value = false }
}
async function save() {
  if (saving.value) return
  if (!columns.value.some(row => row.isList === '1')) { proxy!.$modal.msgError('至少选择一个可生成字段'); return }
  const valid = await Promise.all([basicInfo.value.$refs.basicInfoForm, genInfo.value.$refs.genInfoForm].map(form => form.validate().catch(() => false)))
  if (!valid.every(Boolean)) { proxy!.$modal.msgError('请检查基本信息与生成信息'); return }
  saving.value = true; error.value = ''
  try { await updateGenTable({ ...info.value, tplCategory: 'crud', genType: '0', columns: columns.value.map((row, index) => ({ ...row, sort: index + 1 })) }); proxy!.$modal.msgSuccess('生成配置已保存'); await load() }
  catch (e: any) { error.value = e?.message || '保存失败，请重试' }
  finally { saving.value = false }
}
onMounted(load)
</script>
<style scoped>
.generator-editor{display:grid;gap:16px;padding:20px;min-width:0}.muted,.field-help{color:var(--el-text-color-secondary);font-size:12px;line-height:1.6}.actions{display:flex;justify-content:center;gap:8px;margin-top:20px}.mobile-columns{display:none}.field-card{border:1px solid var(--el-border-color);border-radius:8px;padding:12px;margin-top:12px}.field-title{display:flex;align-items:center;justify-content:space-between;gap:8px;word-break:break-all}.field-card label{display:block;margin:12px 0;font-size:13px}.field-card :deep(.el-input){margin-top:6px}@media(max-width:600px){.generator-editor{padding:12px;gap:12px}.desktop-columns{display:none}.mobile-columns{display:block}.generator-editor :deep(.el-card__body){padding:12px}.generator-editor :deep(.el-form-item){display:block}.generator-editor :deep(.el-form-item__content){margin-left:0!important}.generator-editor :deep(.el-form-item__label){display:block;width:auto!important;float:none;text-align:left}}
</style>
