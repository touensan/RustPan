<template>
  <AuthShell :width="480">
    <div class="error-copy">
      <h1>没有访问权限</h1>
      <p>当前账号不能打开这个页面。需要使用时，请联系管理员开通。</p>
      <div class="error-actions">
        <el-button type="primary" @click="router.push('/')">返回首页</el-button>
        <el-button @click="back">返回上一页</el-button>
      </div>
    </div>
  </AuthShell>
</template>

<script setup lang="ts">
import { useRoute, useRouter } from 'vue-router'
import AuthShell from '@/components/AuthShell.vue'

const route = useRoute()
const router = useRouter()
function back() {
  if (route.query.noGoBack) router.push('/')
  else router.go(-1)
}
</script>

<style scoped>
.error-copy { text-align: center; }
.error-copy h1 { margin: 0; font-size: 20px; font-weight: 650; }
.error-copy p { margin: 6px 0 22px; color: var(--wy-muted); font-size: 14px; line-height: 1.75; }
.error-actions { display: flex; flex-wrap: wrap; justify-content: center; gap: 10px; }
.error-actions .el-button { min-width: 120px; margin: 0; }
</style>
