<template>
  <el-form ref="genInfoForm" :model="info" :rules="rules" label-width="120px">
    <el-alert title="仅下载 Rust 单表模板 ZIP" description="包含 SQLx 数据模型、分页查询及元数据。接入前需要补充实际业务授权和写入验证；不自动生成前端、菜单或服务器文件。" type="info" :closable="false" style="margin-bottom:20px" />
    <el-form-item label="模块名" prop="moduleName"><el-input v-model="info.moduleName" maxlength="64" placeholder="例如 business" /></el-form-item>
    <el-form-item label="业务名" prop="businessName"><el-input v-model="info.businessName" maxlength="64" placeholder="例如 document" /></el-form-item>
    <el-form-item label="功能名称" prop="functionName"><el-input v-model="info.functionName" maxlength="100" /></el-form-item>
  </el-form>
</template>
<script setup lang="ts">
defineProps<{ info: Record<string, any> }>()
const rules = {
  moduleName: [{ required: true, message: '请输入模块名', trigger: 'blur' }, { pattern: /^[A-Za-z_][A-Za-z0-9_]*$/, message: '模块名只能含英文字母、数字和下划线', trigger: 'blur' }],
  businessName: [{ required: true, message: '请输入业务名', trigger: 'blur' }, { pattern: /^[A-Za-z_][A-Za-z0-9_]*$/, message: '业务名只能含英文字母、数字和下划线', trigger: 'blur' }],
  functionName: [{ required: true, message: '请输入功能名称', trigger: 'blur' }]
}
</script>
