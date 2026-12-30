<template>
  <el-card shadow="never" class="transfer-settings">
    <template #header><h2>认证与传输连通</h2></template>
    <p>上传与下载可使用转发到本站的 HTTPS 加速域名。留空使用本站入口；保存时检查实例、跨域和下载分段读取。</p>
    <el-alert v-if="error" :title="error" type="error" :closable="false" show-icon />
    <el-form label-position="top" @submit.prevent="save">
      <el-form-item label="上传加速域名"><el-input v-model="form.uploadBaseUrl" placeholder="https://upload.example.com" :disabled="!editable" /></el-form-item>
      <el-form-item label="下载加速域名"><el-input v-model="form.downloadBaseUrl" placeholder="https://download.example.com" :disabled="!editable" /></el-form-item>
      <p>仅设置由你信任并管理的反向代理。上传认证信息会发送到该域名；受控文件仍校验本人会话、审核和访问权限。</p>
      <div class="actions"><el-button v-if="editable" type="primary" native-type="submit" :loading="busy">验证并保存</el-button><el-button v-if="root" :loading="testing" @click="testTransfer">测试传输链路</el-button><el-button v-if="root" :loading="authTesting" @click="testAuth">测试快捷登录</el-button></div>
    </el-form>
    <el-alert v-if="message" :title="message" type="success" :closable="false" show-icon />
    <el-table v-if="results.length" :data="results" size="small"><el-table-column prop="name" label="链路" width="100"/><el-table-column prop="origin" label="域名" min-width="180"/><el-table-column prop="latencyMs" label="耗时（ms）" width="110"/><el-table-column prop="detail" label="检查结果" min-width="180"/></el-table>
  </el-card>
</template>
<script setup lang="ts">
import { onMounted, reactive, ref, computed } from 'vue'
import { ElMessage } from 'element-plus'
import { getToken } from '@/utils/auth'
import useUserStore from '@/store/modules/user'
const store=useUserStore(), root=computed(()=>Number(store.id)===1), editable=computed(()=>root.value&&store.permissions.includes('*:*:*'))
const form=reactive({uploadBaseUrl:'',downloadBaseUrl:''}),busy=ref(false),testing=ref(false),authTesting=ref(false),error=ref(''),message=ref(''),results=ref<any[]>([])
async function api(method:string,path:string,body?:unknown){const response=await fetch('/api/pan/manage/transfer/'+path,{method,credentials:'same-origin',headers:{'Content-Type':'application/json',Authorization:'Bearer '+getToken()},...(body===undefined?{}:{body:JSON.stringify(body)}),signal:AbortSignal.timeout(50000)});const value=await response.json();if(!response.ok||value.code!==200)throw new Error(value.msg||'操作失败');return value.data}
async function save(){busy.value=true;error.value='';message.value='';try{await api('PUT','config',form);ElMessage.success('传输配置已验证并保存')}catch(e){error.value=e instanceof Error?e.message:'保存失败'}finally{busy.value=false}}
async function testTransfer(){testing.value=true;error.value='';message.value='';results.value=[];try{const value=await api('POST','test',{});results.value=[{name:'上传',...value.upload,detail:'实例与跨域预检通过'},{name:'下载',...value.download,detail:'实例、跨域及 Range 字节通过'}];message.value='传输链路检查通过'}catch(e){error.value=e instanceof Error?e.message:'检查失败'}finally{testing.value=false}}
async function testAuth(){authTesting.value=true;error.value='';message.value='';try{const value=await api('POST','auth-test',{});if(value.ok)message.value=value.message;else error.value=value.message}catch(e){error.value=e instanceof Error?e.message:'认证检查失败'}finally{authTesting.value=false}}
onMounted(async()=>{try{Object.assign(form,await api('GET','config'))}catch(e){error.value=e instanceof Error?e.message:'配置读取失败'}})
</script>
<style scoped>
.transfer-settings{margin-top:20px}.transfer-settings h2{margin:0;font-size:17px}.transfer-settings p{color:var(--el-text-color-secondary);line-height:1.65}.actions{display:flex;flex-wrap:wrap;gap:10px;margin:16px 0}.actions .el-button{margin-left:0}.el-alert{margin:12px 0}
</style>
