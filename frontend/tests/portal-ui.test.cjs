const { test } = require('node:test')
const assert = require('node:assert/strict')
const fs = require('node:fs')
const path = require('node:path')

const read = file => fs.readFileSync(path.join(__dirname, '../src', file), 'utf8')

test('file detail lets the browser paint images as bytes arrive', () => {
  const detail = read('portal/FileDetail.vue')
  assert.match(detail, /<img[^>]+class="native-image"[^>]+:src="mediaUrl"/)
  assert.match(detail, /decoding="auto"/)
  assert.doesNotMatch(detail, /<el-image/)
  assert.doesNotMatch(detail, /v-if="!previewError && previewVisible"/)
  assert.doesNotMatch(detail, /previewVisible/)
  assert.doesNotMatch(detail, /\.preview-progress-note\{position:absolute/)
  assert.doesNotMatch(detail, /native-image[^}]+visibility\s*:\s*hidden/)
  assert.match(detail, /mediaUrl\.value = directUrl/)
})

test('image enlargement is scoped to the current preview and owns Escape', () => {
  const detail = read('portal/FileDetail.vue')
  assert.match(detail, /<button class="image-zoom"[^>]+@click="openImage"/)
  assert.match(detail, /<ElImageViewer[^>]+:url-list="\[mediaUrl\]"[^>]+teleported/)
  assert.match(detail, /function closePreview\(\) \{\s*imageScale\.value = 0/)
  assert.match(read('portal/App.vue'), /event\.composedPath\(\)\.some\(.*\.el-image-viewer__wrapper.*return/)
})

test('restricted files retain details while all content exits stay disabled', () => {
  const detail = read('portal/FileDetail.vue')
  assert.doesNotMatch(detail, /title="暂时无法访问文件"/)
  assert.match(detail, /v-if="contentRestricted" class="restricted-preview"/)
  assert.match(detail, /文件详情仍可查看；预览、下载和外部引用将在检测通过后开放/)
  assert.match(detail, /:disabled="contentRestricted \|\| \(file\.priceCents/)
  assert.match(detail, /if \(!file\.value \|\| downloading\.value \|\| contentRestricted\.value\) return/)
  assert.match(detail, /if \(!file\.value \|\| !previewKind\.value \|\| previewLoading\.value \|\| contentRestricted\.value\) return/)
  assert.match(detail, /file\.value\?\.contentAllowed === false/)
  assert.match(detail, /file\.value\?\.referenceAllowed === false/)
  assert.match(detail, /computed<SecurityQueue \| undefined>/)
  assert.match(detail, /queue\?\.ahead \?\? file\.value\?\.securitySummary\?\.queueAhead \?\? file\.value\?\.queueAhead/)
  assert.match(detail, /queue\?\.estimatedStartSeconds \?\? file\.value\?\.securitySummary\?\.etaSeconds \?\? file\.value\?\.etaSeconds/)
  assert.match(detail, /onBeforeUnmount\(\(\) => \{[\s\S]*version\+\+[\s\S]*if \(statusTimer !== undefined\) window\.clearTimeout\(statusTimer\)/)
})

test('completed uploads use a compact result row and expose queue estimates', () => {
  const upload = read('portal/GuestUpload.vue')
  assert.match(upload, /<el-progress v-if="task\.state !== 'complete'"/)
  assert.match(upload, /class="guest-result-line"/)
  assert.match(upload, /deliverySummary\(task\)/)
  assert.match(upload, /queue\?\.ahead\?\?summary\?\.queueAhead\?\?task\.queueAhead/)
  assert.match(upload, /queue\?\.estimatedStartSeconds\?\?summary\?\.etaSeconds\?\?task\.etaSeconds/)
  assert.match(upload, /manual_review:'可能有风险'/)
  assert.doesNotMatch(upload, /task\.message = '文件已保存；下方只显示当前授权允许的链接。'/)
  assert.match(upload, /v-if="memberPaid"/)
  assert.match(upload, /免费存储：审核通过后固定公开展示/)
  assert.match(upload, /memberPaid\.value=quota\.paidEntitlement/)
})

test('upload delivery and moderation queue types match the API contract', () => {
  const pan = read('api/pan.ts')
  const portal = read('portal/api.ts')
  const guest = read('portal/guest-api.ts')
  const summary = read('components/SecuritySummary.vue')

  assert.match(pan, /export interface SecurityQueue[\s\S]*position\?: number \| null[\s\S]*ahead\?: number \| null[\s\S]*estimatedStartSeconds\?: number \| null[\s\S]*estimatedCompletionSeconds\?: number \| null[\s\S]*averageProcessingSeconds\?: number \| null/)
  assert.match(pan, /export interface UploadDelivery[\s\S]*contentAllowed: boolean[\s\S]*referenceAllowed: boolean[\s\S]*downloadUrl: string \| null[\s\S]*previewUrl: string \| null/)
  assert.match(pan, /completePanUpload[^\n]+panRequest<UploadDelivery>/)
  assert.match(guest, /export type GuestDelivery = UploadDelivery/)
  assert.match(guest, /finishGuestSession[^\n]+guestRequest<GuestDelivery>/)
  assert.match(portal, /contentAllowed\?: boolean; referenceAllowed\?: boolean/)
  assert.match(portal, /downloadUrl\?: string \| null; previewUrl\?: string \| null/)
  assert.match(summary, /<div class="security-description">/)
  assert.doesNotMatch(summary, /queueOwnsDescription/)
  assert.match(summary, /queue\.estimatedCompletionSeconds/)
  assert.match(summary, /queue\?\.estimatedStartSeconds/)
})

test('public file speeds replace capacity policy while language routing remains available', () => {
  const app = read('portal/App.vue')
  const home = read('portal/Home.vue')
  const languages = read('portal/languages.ts')
  const i18n = read('portal/i18n.ts')
  const entries = [...languages.matchAll(/\['[^']+', '[^']+', '[^']+'\]/g)]
  assert.equal(entries.length, 66)
  assert.match(app, /class="language-select"/)
  assert.match(app, /localizedPath\(`\$\{location\.pathname\}\$\{location\.search\}\$\{location\.hash\}`/)
  assert.doesNotMatch(home, /class="storage-banner"/)
  assert.match(home, /高速文件/); assert.match(home, /普通文件/)
  assert.doesNotMatch(home, /class="file-retention"/)
  assert.doesNotMatch(home, /storageProfile\.deletionHint/)
  assert.match(i18n, /if \(translated === target\.source\) return/)
  assert.match(i18n, /document\.querySelector\('title'\)/)
  assert.match(i18n, /observer\.observe\(title/)
  assert.match(i18n, /characterData: true/)
  assert.match(i18n, /attributeFilter: \['placeholder', 'aria-label', 'title'\]/)
})

test('public file list keeps useful content visible while requests refresh', () => {
  const home = read('portal/Home.vue')
  const api = read('portal/api.ts')
  assert.match(home, /class="list-skeleton"/)
  assert.match(home, /class="drive-list" :class="\{ 'is-refreshing': refreshing \}"/)
  assert.match(home, /controller\?\.abort\(\)/)
  assert.match(home, /hasLoaded\.value = true/)
  assert.doesNotMatch(home, /v-loading="loading" class="drive-list"/)
  assert.doesNotMatch(home, /files\.value = \[\][\s\S]{0,100}公开文件加载失败/)
  assert.match(api, /getPublicHome = \([^\n]+signal\?: AbortSignal\)/)
})

test('Whiteyun logo is self-hosted, sign-up follows site settings', () => {
  const app = read('portal/App.vue')
  assert.ok(app.includes('/admin/whiteyun.svg'))
  assert.match(app, /site.auth.allowRegister/)
  for (const html of ['../portal/index.html','../index.html']) {
    assert.ok(fs.readFileSync(path.join(__dirname,html),'utf8').includes('/admin/whiteyun.svg'))
  }
  assert.doesNotMatch(read('portal/Home.vue'), /teamQr/)
})

test('legacy short share codes reach the public share API', () => {
  const share = read('portal/Share.vue')
  assert.match(share, /\^\[A-Za-z0-9\]\{1,64\}\$/)
  assert.doesNotMatch(share, /\^\[a-f0-9\]\{32\}\$/)
  assert.ok(/^[A-Za-z0-9]{1,64}$/.test('ABCDE12345'))
  assert.ok(/^[A-Za-z0-9]{1,64}$/.test('A15legacyShare9'))
  assert.ok(!/^[A-Za-z0-9]{1,64}$/.test('../unsafe'))
})

test('background and limited reviews display the reported scope on accessible files', () => {
  const home = read('portal/Home.vue')
  const detail = read('portal/FileDetail.vue')
  assert.match(home, /return file\.securitySummary\?\.displayStatus \|\| '已通过'/)
  assert.match(detail, /const fileStatusText = computed\(\s*\(\) => file\.value\?\.securitySummary\?\.displayStatus/)
  assert.match(detail, /const moderationActive[^\n]+securitySummary\?\.asyncModeration/)
})

test('phones never zoom the page when a field is focused', () => {
  for (const file of ['../index.html', '../portal/index.html']) {
    const html = fs.readFileSync(path.join(__dirname, file), 'utf8')
    assert.match(html, /name="viewport" content="[^"]*maximum-scale=1, user-scalable=no"/)
  }
  const native = read('assets/styles/whiteyun-native.scss')
  assert.match(native, /pointer: coarse[\s\S]*touch-action: pan-x pan-y[\s\S]*input, textarea, select \{ font-size: 16px !important; \}/)
})
