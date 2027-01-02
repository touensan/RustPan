<template>
  <div class="auth-shell">
    <header class="auth-top">
      <a class="auth-brand" href="/"><img :src="'/admin/whiteyun.svg'" alt="Whiteyun" /><strong>{{ title }}</strong></a>
      <a v-if="split" class="auth-home" href="/"><WyIcon :d="iLeft" />返回首页</a>
    </header>
    <slot name="before" />
    <section v-loading="loading" class="auth-card" :class="{ 'is-split': split }" :style="{ '--card': `${width}px` }">
      <aside v-if="split" class="auth-intro">
        <h2>你的文件，随时可用</h2>
        <ul>
          <li v-for="item in points" :key="item.title"><i class="kind-tile"><WyIcon :d="item.icon" /></i><div><strong>{{ item.title }}</strong><p>{{ item.text }}</p></div></li>
        </ul>
      </aside>
      <div class="auth-body"><slot /></div>
    </section>
  </div>
</template>

<script setup lang="ts">
// 登录、注册、锁屏和错误页共用：浅灰底、一张白卡。split 时左侧是简短介绍，右侧是表单。
import WyIcon from '@/components/WyIcon.vue'
import { iEye, iLeft, iShare, iShield, iUpload } from '@/icons/line'

withDefaults(defineProps<{ title?: string; loading?: boolean; width?: number; split?: boolean }>(), { title: 'RustPan', loading: false, width: 440, split: false })
const points = [
  { icon: iUpload, title: '断点续传', text: '大文件分片上传，中断后接着传' },
  { icon: iShare, title: '分享可控', text: '公开、仅链接或私有，可加提取码' },
  { icon: iEye, title: '在线预览', text: '图片、音视频、文本和 PDF 直接打开' },
  { icon: iShield, title: '安全检测', text: '上传后自动检测，状态随时可查' },
]
</script>

<style scoped>
.auth-shell { display: flex; flex-direction: column; align-items: center; min-height: 100vh; box-sizing: border-box; padding: 0 16px 48px; background: var(--wy-bg); color: var(--wy-text); }
.auth-top { display: flex; align-items: center; justify-content: space-between; width: 100%; max-width: 1040px; height: 76px; flex: 0 0 auto; }
.auth-brand { display: flex; align-items: center; gap: 10px; min-width: 0; color: var(--wy-text); }
.auth-brand img { display: block; flex: 0 0 auto; width: 38px; height: 38px; object-fit: contain; }
.auth-brand strong { overflow: hidden; font-size: 17px; font-weight: 650; text-overflow: ellipsis; white-space: nowrap; }
.auth-home { display: inline-flex; flex: 0 0 auto; align-items: center; gap: 4px; padding: 7px 12px 7px 8px; border-radius: 10px; color: var(--wy-muted); font-size: 14px; }
.auth-home:hover { background: var(--wy-soft-strong); color: var(--wy-text); }
.auth-home .wy-icon { font-size: 16px; }
.auth-card { width: min(var(--card), 100%); margin: auto; border-radius: 20px; background: var(--wy-surface); box-shadow: var(--wy-shadow); }
.auth-card.is-split { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1.12fr); width: min(920px, 100%); padding: 10px; }
.auth-body { min-width: 0; padding: 30px 34px 32px; }
.is-split .auth-body { padding: 24px 34px 26px; }
.auth-intro { display: flex; flex-direction: column; justify-content: center; padding: 32px 30px; border-radius: 13px; background: var(--wy-soft); }
.auth-intro h2 { margin: 0 0 26px; font-size: 22px; font-weight: 650; line-height: 1.4; }
.auth-intro ul { display: grid; gap: 22px; margin: 0; padding: 0; list-style: none; }
.auth-intro li { display: flex; align-items: center; gap: 14px; }
.auth-intro .kind-tile { --tile: 42px; background: var(--wy-surface); }
.auth-intro strong { font-size: 14px; font-weight: 600; line-height: 20px; }
.auth-intro p { margin: 1px 0 0; color: var(--wy-muted); font-size: 13px; line-height: 1.6; }
@media (max-width: 820px) {
  .auth-card.is-split { display: block; width: min(440px, 100%); padding: 0; }
  .auth-intro { display: none; }
  .is-split .auth-body { padding: 24px 26px 28px; }
}
@media (max-width: 520px) {
  .auth-shell { padding: 0 12px 28px; }
  .auth-top { height: 66px; }
  .auth-brand img { width: 34px; height: 34px; }
  .auth-card { margin: 8px 0 auto; border-radius: 18px; }
  .auth-body, .is-split .auth-body { padding: 20px 18px 22px; }
}
</style>
