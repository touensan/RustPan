<template>
  <AuthShell :width="480">
    <div class="error-copy">
      <h1>找不到这个页面</h1>
      <p>页面可能已经移走，或者地址输错了。检查一下网址，或者回到首页继续。</p>
      <div class="error-actions"><el-button type="primary" @click="router.push('/index')">返回首页</el-button></div>
    </div>
  </AuthShell>
</template>

<script setup lang="ts">
import { useRouter } from 'vue-router'
import AuthShell from '@/components/AuthShell.vue'

const router = useRouter()
</script>

<style scoped>
.error-copy { text-align: center; }
.error-copy h1 { margin: 0; font-size: 20px; font-weight: 650; }
.error-copy p { margin: 6px 0 22px; color: var(--wy-muted); font-size: 14px; line-height: 1.75; }
.error-actions { display: flex; flex-wrap: wrap; justify-content: center; gap: 10px; }
.error-actions .el-button { min-width: 120px; margin: 0; }
</style>
