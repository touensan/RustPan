<template>
  <section class="api-docs-page">
    <header class="api-docs-heading">
      <div><h1>API 文档</h1><p>无需登录即可查阅接口说明；实际调用使用登录后签发的 API Key。</p></div>
      <a class="primary-link" href="/admin/pan/api">登录管理 API Key</a>
    </header>
    <el-card shadow="never" class="api-docs-card">
      <template #header><div class="section-heading"><h2>调用方式</h2><span class="secondary">Base URL：{{ origin }}</span></div></template>
      <p>在请求头中传入 <code>Authorization: Bearer YOUR_API_KEY</code>。接口仍会校验账户权限、上传额度和文件审核状态。</p>
      <div class="endpoint-table" role="table" aria-label="API 接口列表">
        <div class="endpoint-row endpoint-head" role="row"><strong>方法</strong><strong>接口</strong><strong>用途</strong></div>
        <div v-for="item in endpoints" :key="item.method + item.url" class="endpoint-row" role="row"><span class="method" :class="`is-${item.method.toLowerCase()}`">{{ item.method }}</span><code>{{ item.url }}</code><span>{{ item.description }}</span></div>
      </div>
    </el-card>
    <el-card shadow="never" class="api-docs-card">
      <template #header><h2>请求示例</h2></template>
      <pre><code>{{ example }}</code></pre>
      <p>分片上传先创建会话，按响应中的 <code>chunkBytes</code> 上传各分片，再提交完成；重复完成同一会话会返回同一个文件。</p>
      <h3>取消未完成上传，释放并发名额</h3>
      <p>请保存创建会话返回的 <code>uploadId</code>。暂停或中断客户端请求会保留续传会话，仍占用上传名额；放弃上传时，请使用具有 <code>upload</code> 权限的 API Key 调用下方取消接口。</p>
      <pre><code>{{ cancelExample }}</code></pre>
      <p>将 <code>UPLOAD_ID</code> 换成会话 ID。返回 <code>status: canceled</code> 后会释放该任务的并发名额和账户预留空间；正在写入的暂存文件会在写入退出后清理。重复取消可安全重试，已完成会话返回 <code>completed</code>，不会删除已保存文件。</p>
      <p>请求超时后先用 <code>GET /api/pan/uploads/{id}</code> 查询状态，再决定续传或取消，避免不断新建会话。取消不是删除文件，无需给 API Key 增加 <code>delete</code> 权限；兼容入口的 <code>action=delete</code> 用于删除文件，不能取消上传会话。</p>
      <p class="secondary">兼容入口 <code>/pan/api</code> 支持 me、files、info、links、delete、pack_download。旧查询参数 <code>api_key</code> 仅用于兼容，推荐使用请求头。上传表单字段 file / myfile 之前需先放置 api_key、name、size 和 maxOverageCents。</p>
    </el-card>
  </section>
</template>

<script setup lang="ts">
import { onMounted } from 'vue'
const origin = location.origin
const endpoints = [
  { method: 'GET', url: '/api/pan/files', description: '查询本人文件' },
  { method: 'POST', url: '/api/pan/uploads', description: '创建分片上传会话' },
  { method: 'GET', url: '/api/pan/uploads/{id}', description: '查询本人上传会话状态及已收分片' },
  { method: 'DELETE', url: '/api/pan/uploads/{id}', description: '取消未完成上传，释放并发名额与预留空间' },
  { method: 'PUT', url: '/api/pan/uploads/{id}/parts/{index}', description: '提交分片，序号从 0 开始' },
  { method: 'POST', url: '/api/pan/uploads/{id}/complete', description: '完成上传并进入审核' },
  { method: 'GET', url: '/api/pan/files/{id}/download', description: '受控下载，支持 Range' },
  { method: 'POST', url: '/api/pan/files/batch', description: '批量回收本人文件' },
  { method: 'POST', url: '/pan/api?action=pack_download', description: '创建文件打包任务' }
]
const example = `curl -H 'Authorization: Bearer YOUR_API_KEY' '${origin}/api/pan/files?pageSize=10'`
const cancelExample = `curl -X DELETE -H 'Authorization: Bearer YOUR_API_KEY' '${origin}/api/pan/uploads/UPLOAD_ID'`
onMounted(() => {
  document.title = '开放接口 - 白云Rust外链网盘'
  document.querySelector('meta[name="robots"]')?.setAttribute('content', 'index, follow')
})
</script>

<style scoped>
.api-docs-page { display: grid; gap: 14px; }
.api-docs-heading { display: flex; align-items: center; justify-content: space-between; gap: 20px; }
.api-docs-heading p { margin: 2px 0 0; color: var(--wy-muted); font-size: 13.5px; }
.api-docs-heading .primary-link { flex-shrink: 0; }
.api-docs-card p { margin: 0 0 14px; font-size: 14px; line-height: 1.8; }
.api-docs-card p:last-child { margin-bottom: 0; }
.api-docs-card h3 { margin: 22px 0 6px; font-size: 15px; font-weight: 600; }
.api-docs-card p code { padding: 2px 7px; border-radius: 6px; background: var(--wy-soft-strong); font-size: 13px; overflow-wrap: anywhere; }
.endpoint-row { display: grid; grid-template-columns: 76px minmax(280px, 1.25fr) minmax(180px, 1fr); align-items: center; gap: 12px; min-height: 46px; padding: 9px 14px; border-bottom: 1px solid var(--wy-line); font-size: 13.5px; }
.endpoint-row:last-child { border-bottom: 0; }
.endpoint-row.endpoint-head { min-height: 38px; border: 0; border-radius: 10px; background: var(--wy-soft); color: var(--wy-muted); font-size: 12.5px; }
.endpoint-head strong { font-weight: 500; }
.method { justify-self: start; padding: 2px 8px; border-radius: 6px; background: var(--wy-soft-strong); color: var(--wy-regular); font-size: 11.5px; font-weight: 700; line-height: 18px; }
.method.is-get { color: var(--wy-success-ink); }
.method.is-post, .method.is-put { color: var(--wy-accent-ink); }
.method.is-delete { color: var(--wy-danger-ink); }
.endpoint-row code { overflow-wrap: anywhere; }
pre { margin: 0 0 16px; padding: 18px; overflow: auto; border-radius: var(--wy-r-md); background: var(--wy-soft); font-size: 13px; line-height: 1.75; }
@media (max-width: 700px) {
  .api-docs-page { gap: 12px; }
  .api-docs-heading { flex-direction: column; align-items: flex-start; gap: 12px; }
  .endpoint-row { grid-template-columns: 58px minmax(0, 1fr); gap: 4px 10px; padding: 12px 4px; }
  .endpoint-row > *:last-child { grid-column: 2; color: var(--wy-muted); }
  .endpoint-row.endpoint-head { display: none; }
  .section-heading { flex-wrap: wrap; gap: 4px 16px; }
  pre { padding: 14px; }
}
</style>
