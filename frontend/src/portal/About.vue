<template>
  <section class="about-page">
    <header class="about-hero">
      <h1>关于本站</h1>
      <p>白云Rust外链网盘专注于文件上传、在线预览、公开分享、受控下载与账户管理，为个人用户、站长和小型团队提供清晰易用的网页文件服务。</p>
      <div class="about-actions"><router-link class="primary-link" to="/upload">上传文件</router-link><a v-if="site?.contact.contactEnabled && site.contact.contactEmail" class="about-mail" :href="'mailto:' + site.contact.contactEmail">联系站长</a></div>
    </header>

    <div class="about-grid strengths">
      <article><span class="kind-tile"><WyIcon :d="iUpload" /></span><div><h2>可靠传输</h2><p>支持分片上传、断点续传与批量处理，大文件传输失败后无需全部重来。</p></div></article>
      <article><span class="kind-tile"><WyIcon :d="iLock" /></span><div><h2>受控分享</h2><p>公开、隐藏与私有访问相互隔离，并支持提取码、付费授权和服务端权限校验。</p></div></article>
      <article><span class="kind-tile"><WyIcon :d="iEye" /></span><div><h2>在线预览</h2><p>常见图片、音视频、文本与 PDF 可直接预览，办公文档通过受控临时地址打开。</p></div></article>
      <article><span class="kind-tile"><WyIcon :d="iShield" /></span><div><h2>安全与治理</h2><p>结合自动检测、站点规则与人工复核，文件访问状态和检测结论清晰可见。</p></div></article>
    </div>

    <section class="about-section">
      <div class="section-title"><h2>从上传到长期保存</h2></div>
      <div class="stack-list">
        <article><strong>普通文件服务</strong><p>登录后可以管理自己上传的文件。游客上传由站长按需开放。</p></article>
        <article><strong>高速文件服务</strong><p>可用带宽与存储额度取决于站点配置和账号权限。</p></article>
        <article><strong>安全与权限</strong><p>文件安全检测、访问权限、提取码与付费授权共同保护每一次交付。</p></article>
        <article><strong>网页端管理</strong><p>无需安装客户端，上传、预览、分享、下载和账户管理均可在网页完成。</p></article>
      </div>
    </section>

    <section class="about-section disclaimer-panel">
      <div class="section-title"><h2>免责声明</h2></div>
      <div class="notice-copy">
        <p>本站仅提供文件存储、分享与技术处理服务，不代表本站认可、保证或推荐用户上传的内容。上传者应确保对文件拥有合法权利，并对内容的真实性、合法性和安全性负责。</p>
        <p>请勿上传违法违规、侵犯他人著作权或隐私、含恶意程序及其他可能损害第三方权益的内容。自动安全检测只能作为辅助判断，不能保证发现全部未知风险；下载和使用文件前请自行核实并采取必要的安全措施。</p>
        <p>若发现涉嫌侵权或其他不当内容，请将具体文件链接、问题说明及必要的权利证明发送给站长，我们会核实并按适用规则处理。</p>
      </div>
    </section>

    <section v-if="site?.contact.contactEnabled && site.contact.contactEmail" class="about-contact">
      <div><h2>联系站长</h2><p>问题反馈、侵权投诉或合作建议，请发送邮件并尽量附上相关文件链接和说明。</p></div>
      <a :href="'mailto:' + site.contact.contactEmail">{{ site.contact.contactEmail }}</a>
    </section>
  </section>
</template>

<script setup lang="ts">
import WyIcon from '@/components/WyIcon.vue'
import { iEye, iLock, iShield, iUpload } from '@/icons/line'
import { onMounted } from 'vue'
import type { PortalSite } from './api'

defineProps<{ site?: PortalSite }>()
onMounted(() => {
  document.title = '关于本站 - 白云Rust外链网盘'
  document.querySelector('meta[name="robots"]')?.setAttribute('content', 'index, follow')
})
</script>

<style scoped>
.about-page { display: grid; gap: 14px; }
.about-hero, .about-grid, .about-section, .about-contact { border-radius: var(--wy-r-lg); background: var(--wy-surface); box-shadow: var(--wy-shadow); }
.about-hero { padding: 30px 32px; }
.about-hero h1 { font-size: 26px; }
.about-hero p { max-width: 760px; margin: 6px 0 0; color: var(--wy-muted); font-size: 14.5px; line-height: 1.8; }
.about-actions { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin-top: 20px; }
.about-mail { display: inline-flex; align-items: center; min-height: 36px; padding: 7px 16px; border: 1px solid var(--wy-border); border-radius: var(--wy-r-sm); color: var(--wy-text); font-size: 14px; font-weight: 500; line-height: 1.5; }
.about-mail:hover { background: var(--wy-soft); text-decoration: none; }
.about-grid { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); padding: 24px 8px; }
.about-grid article { padding: 0 24px; }
.about-grid article + article { border-left: 1px solid var(--wy-line); }
.about-grid .kind-tile { --tile: 42px; margin-bottom: 12px; }
.about-grid p, .stack-list p, .about-contact p { margin: 4px 0 0; color: var(--wy-muted); font-size: 13.5px; line-height: 1.75; }
.about-section { padding: 22px 32px 24px; }
.section-title { margin-bottom: 8px; }
.section-title h2, .about-contact h2 { font-size: 17px; }
.stack-list article { display: grid; grid-template-columns: 180px minmax(0, 1fr); gap: 16px; padding: 13px 0; border-bottom: 1px solid var(--wy-line); }
.stack-list article:last-child { padding-bottom: 0; border-bottom: 0; }
.stack-list strong { font-size: 14px; font-weight: 600; }
.stack-list p { margin: 0; }
.notice-copy { display: grid; gap: 8px; }
.notice-copy p { max-width: 80em; margin: 0; color: var(--wy-regular); font-size: 13.5px; line-height: 1.85; }
.about-contact { display: flex; align-items: center; justify-content: space-between; gap: 28px; padding: 22px 32px; }
.about-contact > a { flex-shrink: 0; font-size: 15px; font-weight: 600; }
@media (max-width: 1000px) {
  .about-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 22px 0; }
  .about-grid article:nth-child(odd) { border-left: 0; }
}
@media (max-width: 680px) {
  .about-page { gap: 12px; }
  .about-hero, .about-grid, .about-section, .about-contact { border-radius: 16px; }
  .about-hero { padding: 20px 18px; }
  .about-hero h1 { font-size: 22px; }
  .about-grid { grid-template-columns: minmax(0, 1fr); gap: 0; padding: 6px 18px; }
  .about-grid article { display: flex; align-items: flex-start; gap: 14px; padding: 14px 0; }
  .about-grid article + article { border-top: 1px solid var(--wy-line); border-left: 0; }
  .about-grid .kind-tile { margin: 0; }
  .about-section { padding: 18px; }
  .stack-list article { grid-template-columns: minmax(0, 1fr); gap: 2px; }
  .about-contact { flex-direction: column; align-items: flex-start; gap: 12px; padding: 18px; }
}
</style>
