<template>
  <section class="about-page">
    <header class="about-hero">
      <span class="about-kicker">白云Rust外链网盘</span>
      <h1>关于本站</h1>
      <p>白云Rust外链网盘专注于文件上传、在线预览、公开分享、受控下载与账户管理，为个人用户、站长和小型团队提供清晰易用的网页文件服务。</p>
      <div class="about-actions"><router-link class="primary-link" to="/upload">上传文件</router-link></div>
    </header>

    <div class="about-grid strengths">
      <article><el-icon><UploadFilled /></el-icon><div><h2>可靠传输</h2><p>支持分片上传、断点续传与批量处理，大文件传输失败后无需全部重来。</p></div></article>
      <article><el-icon><Lock /></el-icon><div><h2>受控分享</h2><p>公开、隐藏与私有访问相互隔离，并支持提取码、付费授权和服务端权限校验。</p></div></article>
      <article><el-icon><View /></el-icon><div><h2>在线预览</h2><p>常见图片、音视频、文本与 PDF 可直接预览，办公文档通过受控临时地址打开。</p></div></article>
      <article><el-icon><CircleCheckFilled /></el-icon><div><h2>安全与治理</h2><p>结合自动检测、站点规则与人工复核，文件访问状态和检测结论清晰可见。</p></div></article>
    </div>

    <section class="about-section">
      <div class="section-title"><span>服务组成</span><h2>从上传到长期保存</h2></div>
      <div class="stack-list">
        <article><strong>普通文件服务</strong><p>登录后可以管理自己上传的文件。游客上传由站长按需开放。</p></article>
        <article><strong>高速文件服务</strong><p>可用带宽与存储额度取决于站点配置和账号权限。</p></article>
        <article><strong>安全与权限</strong><p>文件安全检测、访问权限、提取码与付费授权共同保护每一次交付。</p></article>
        <article><strong>网页端管理</strong><p>无需安装客户端，上传、预览、分享、下载和账户管理均可在网页完成。</p></article>
      </div>
    </section>

    <section class="about-section disclaimer-panel">
      <div class="section-title"><span>使用须知</span><h2>免责声明</h2></div>
      <div class="notice-copy">
        <p>本站仅提供文件存储、分享与技术处理服务，不代表本站认可、保证或推荐用户上传的内容。上传者应确保对文件拥有合法权利，并对内容的真实性、合法性和安全性负责。</p>
        <p>请勿上传违法违规、侵犯他人著作权或隐私、含恶意程序及其他可能损害第三方权益的内容。自动安全检测只能作为辅助判断，不能保证发现全部未知风险；下载和使用文件前请自行核实并采取必要的安全措施。</p>
        <p>若发现涉嫌侵权或其他不当内容，请将具体文件链接、问题说明及必要的权利证明发送给站长，我们会核实并按适用规则处理。</p>
      </div>
    </section>

    <section v-if="site?.contact.contactEnabled && site.contact.contactEmail" class="about-contact">
      <div><span>联系我们</span><h2>联系站长</h2><p>问题反馈、侵权投诉或合作建议，请发送邮件并尽量附上相关文件链接和说明。</p></div>
      <a :href="'mailto:' + site.contact.contactEmail">{{ site.contact.contactEmail }}</a>
    </section>
  </section>
</template>

<script setup lang="ts">
import { onMounted } from 'vue'
import type { PortalSite } from './api'
defineProps<{ site?: PortalSite }>()
import { CircleCheckFilled, Lock, UploadFilled, View } from '@element-plus/icons-vue'
onMounted(() => {
  document.title = '关于本站 - 白云Rust外链网盘'
  document.querySelector('meta[name="robots"]')?.setAttribute('content', 'index, follow')
})
</script>

<style scoped>
.about-page{display:grid;gap:18px}.about-hero{padding:42px;border:1px solid var(--portal-border);border-radius:16px;background:linear-gradient(135deg,#1769e8,#0b46b5);color:#fff;box-shadow:0 16px 38px rgba(22,83,180,.18)}.about-kicker,.section-title span,.about-contact span{font-size:11px;font-weight:800;letter-spacing:.12em}.about-hero h1{margin:7px 0 8px;font-size:34px}.about-hero p{max-width:730px;margin:0;color:rgba(255,255,255,.86);font-size:15px}.about-actions{display:flex;align-items:center;gap:18px;margin-top:23px}.about-actions .primary-link{background:#fff;color:#1459ca}.about-actions>a:last-child{color:#fff;font-weight:650}.about-grid{display:grid;grid-template-columns:repeat(4,minmax(0,1fr));gap:12px}.about-grid article,.about-section,.about-contact{border:1px solid var(--portal-border);border-radius:13px;background:var(--portal-surface)}.about-grid article{display:flex;gap:13px;padding:20px}.about-grid .el-icon{width:38px;height:38px;flex:0 0 auto;border-radius:10px;background:var(--el-color-primary-light-9);color:var(--el-color-primary);font-size:20px}.about-grid h2,.stack-list h2{font-size:16px}.about-grid p,.stack-list p,.notice-copy p,.about-contact p{margin:6px 0 0;color:var(--portal-muted);font-size:13px;line-height:1.75}.about-section{padding:26px}.section-title{margin-bottom:17px}.section-title span,.about-contact span{color:var(--portal-blue)}.section-title h2,.about-contact h2{margin-top:4px;font-size:21px}.stack-list{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:10px}.stack-list article{padding:17px;border-radius:10px;background:var(--el-fill-color-light)}.stack-list strong{font-size:14px}.notice-copy{display:grid;gap:8px}.notice-copy p{margin:0}.disclaimer-panel{border-left:4px solid var(--el-color-warning)}.about-contact{display:flex;align-items:center;justify-content:space-between;gap:28px;padding:25px 28px}.about-contact>a{flex-shrink:0;padding:12px 18px;border-radius:9px;background:var(--el-color-primary-light-9);font-size:16px;font-weight:750}.about-contact p{max-width:720px}@media(max-width:900px){.about-grid{grid-template-columns:repeat(2,minmax(0,1fr))}}@media(max-width:680px){.about-hero{padding:27px 22px}.about-hero h1{font-size:28px}.about-grid,.stack-list{grid-template-columns:1fr}.about-grid article,.about-section{padding:18px}.about-contact{align-items:flex-start;flex-direction:column;padding:20px}.about-contact>a{font-size:15px}.about-actions{flex-wrap:wrap}}
</style>
