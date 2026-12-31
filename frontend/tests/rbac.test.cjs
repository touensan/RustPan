const { test } = require('node:test')
const assert = require('node:assert/strict')
const fs = require('node:fs')
const path = require('node:path')
const vm = require('node:vm')
const ts = require('typescript')
let actor
function source(file, mocks = {}, globals = {}) {
  const code = ts.transpileModule(fs.readFileSync(path.join(__dirname, '../src', file), 'utf8').replaceAll('import.meta.env', '({})'), {
    compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 }
  }).outputText
  const exports = {}
  vm.runInNewContext(code, { exports, Array, console, ...globals, require(name) {
    if (Object.hasOwn(mocks, name)) return mocks[name]
    if (name === '@/utils/review-text-preview') return source('utils/review-text-preview.ts', {}, { Uint8Array, TextDecoder })
    assert.equal(name, '@/store/modules/user')
    return { default: () => actor }
  } })
  return exports
}
const auth = source('plugins/auth.ts').default
const utils = source('utils/permission.ts')
const directive = source('directive/permission/hasRole.ts').default
test('file detection labels and queue estimates use risk language instead of defaulting to manual review', () => {
  const { moderationDescription, moderationQueueText, securityStatusInfo } = source('utils/security-status.ts')
  const api = fs.readFileSync(path.join(__dirname, '../src/api/pan.ts'), 'utf8')
  for (const [status, label] of [['normal', '检测通过'], ['approved', '人工通过'], ['blocked', '未通过'], ['pending', '待检测'], ['processing', '检测中'], ['manual_review', '可能有风险'], ['unknown', '暂无结论']]) assert.equal(securityStatusInfo(status).label, label)
  assert.equal(moderationQueueText('pending', 4, 83), '前面还有 4 个文件，预计 1 分 23 秒后开始检测')
  assert.equal(moderationQueueText('processing', 0, 12), 'AI 正在检测，预计还需 12 秒')
  assert.match(moderationQueueText('pending', null, null), /正在获取排队位置/)
  assert.match(moderationDescription('图片超过自动分析输入上限'), /输入大小不是内容风险结论/)
  assert.match(api, /summary\?\.source === 'legacy'.*待复核/)
  assert.match(api, /summary\?\.source === 'ai'.*risk >= 0\.78.*可能有风险/)
})
function visible(roles) {
  let removed = false
  directive.mounted({ parentNode: { removeChild() { removed = true } } }, { value: roles })
  return !removed
}
for (const [name, roles, permissions, common, admin, other] of [
  ['ordinary user', ['common'], ['member:read'], true, false, false],
  ['administrator inherits user', ['admin', 'common'], ['member:read', 'system:manage'], true, true, false],
  ['disabled base role', ['admin'], ['system:manage'], false, true, false],
  ['revoked roles', [], [], false, false, false],
  ['superuser', ['admin', 'common'], ['*:*:*'], true, true, true],
  ['superuser without assigned roles', [], ['*:*:*'], true, true, true]
]) {
  test(name, () => {
    actor = { roles, permissions }
    for (const [role, allowed] of [['common', common], ['admin', admin], ['other', other]]) {
      assert.equal(auth.hasRole(role), allowed)
      assert.equal(auth.hasRoleOr(['missing', role]), allowed)
      assert.equal(auth.hasRoleAnd([role]), allowed)
      assert.equal(utils.checkRole([role]), allowed)
      assert.equal(visible([role]), allowed)
    }
    assert.equal(auth.hasPermi('member:read'), permissions.includes('member:read') || permissions.includes('*:*:*'))
    assert.equal(utils.checkPermi(['system:manage']), permissions.includes('system:manage') || permissions.includes('*:*:*'))
    assert.equal(auth.hasRoleOr([]), false)
  })
}

test('refresh clears permissions when all roles are revoked', async () => {
  const store = source('store/modules/user.ts', {
    '@/router': { default: {} },
    '@/plugins/cache': { default: { session: { set() {} } } },
    'element-plus': {},
    '@/api/login': { getInfo: async () => ({ user: {}, roles: [], permissions: [] }) },
    '@/api/pan-account': { getAccountProfile: async () => ({ emailBindingRequired: false }) },
    '@/utils/auth': { getToken: () => '' },
    '@/utils/validate': { isHttp: () => false, isEmpty: () => true },
    '@/store/modules/lock': {},
    '@/utils/avatar': { generatedAvatar: () => 'data:avatar' }
  }, { defineStore: (_, options) => options }).default
  const state = { ...store.state(), roles: ['admin'], permissions: ['*:*:*'] }
  await store.actions.getInfo.call(state)
  assert.equal(state.permissions.length, 0)
  assert.equal(state.roles.includes('admin'), false)
})

test('accepting a session preserves expiry and clears previous grants', () => {
  let saved, unlocked = false
  const store = source('store/modules/user.ts', {
    '@/router': { default: {} },
    '@/plugins/cache': { default: {} },
    'element-plus': {},
    '@/api/login': {},
    '@/api/pan-account': {},
    '@/utils/auth': { getToken: () => '', setToken: (token, expiry) => { saved = { token, expiry } }, removeToken() {} },
    '@/utils/validate': {},
    '@/store/modules/lock': { default: () => ({ unlockScreen() { unlocked = true } }) },
    '@/utils/avatar': { generatedAvatar: () => 'data:avatar' }
  }, { defineStore: (_, options) => options }).default
  const state = { ...store.state(), roles: ['admin'], permissions: ['*:*:*'], emailBindingRequired: true }
  assert.throws(() => store.actions.acceptToken.call(state, 'invalid'), /登录令牌无效/)
  assert.equal(saved, undefined)
  store.actions.acceptToken.call(state, 'a'.repeat(64), 7 * 86400)
  assert.equal(saved.expiry, 7 * 86400)
  assert.equal(state.token, saved.token)
  assert.equal(state.roles.length, 0)
  assert.equal(state.permissions.length, 0)
  assert.equal(state.emailBindingRequired, false)
  assert.equal(unlocked, true)
  store.actions.clearSession.call(state)
  assert.equal(state.token, '')
})

test('dynamic route loading rejects instead of leaving the startup screen pending', () => {
  const permission = fs.readFileSync(path.join(__dirname, '../src/store/modules/permission.ts'), 'utf8')
  assert.match(permission, /new Promise\(\(resolve, reject\)/)
  assert.match(permission, /\.catch\(reject\)/)
})

test('sidebar uses the complete Whiteyun SVG brand and preserves its colors', () => {
  const logo = fs.readFileSync(path.join(__dirname, '../src/layout/components/Sidebar/Logo.vue'), 'utf8')
  assert.doesNotMatch(logo, /brightness\(0\)/)
  assert.doesNotMatch(logo, /getLogoFilter/)
  assert.ok(logo.includes('/admin/whiteyun.svg'))
  assert.match(logo, /RustPan/)
  assert.doesNotMatch(logo, /sidebar-title|logo\.png|logo-light\.png/)
})

test('billing plans explain the concrete service before checkout', () => {
  const billing = fs.readFileSync(path.join(__dirname, '../src/views/pan/billing.vue'), 'utf8')
  assert.match(billing, /购买后你将获得/)
  assert.match(billing, /个人专属空间/)
  assert.match(billing, /单文件上传/)
  assert.match(billing, /并发上传任务/)
  assert.match(billing, /在线预览 \+ API/)
  assert.match(billing, /高速文件，下载与预览更流畅/)
  assert.match(billing, /不会损失剩余天数/)
  assert.doesNotMatch(billing, /单文件使用用户组限制/)
  assert.doesNotMatch(billing, /同组续购延长有效期/)
})

test('paid members can price space and duration extensions separately', () => {
  const billing = fs.readFileSync(path.join(__dirname, '../src/views/pan/billing.vue'), 'utf8')
  const api = fs.readFileSync(path.join(__dirname, '../src/api/pan-billing.ts'), 'utf8')
  assert.match(billing, /自定义扩展/)
  assert.match(billing, /单独加空间/)
  assert.match(billing, /单独续时长/)
  assert.match(billing, /10 GiB \/ 月 ¥2/)
  assert.match(billing, /extension\/quote/)
  assert.match(billing, /kind:'extension'/)
  assert.match(billing, /maxAmountCents:extensionQuote\.value\.totalCents/)
  assert.match(api, /interface ExtensionQuote/)
})

test('membership lifecycle reminders and administrator order mail are visible and durable', () => {
  const billing = fs.readFileSync(path.join(__dirname, '../src/views/pan/billing.vue'), 'utf8')
  const dashboard = fs.readFileSync(path.join(__dirname, '../src/views/index.vue'), 'utf8')
  const settings = fs.readFileSync(path.join(__dirname, '../src/views/system/settings/index.vue'), 'utf8')
  const backend = fs.readFileSync(path.join(__dirname, '../../src/pan_billing.rs'), 'utf8')
  const storage = fs.readFileSync(path.join(__dirname, '../../src/pan_storage.rs'), 'utf8')
  const migration = fs.readFileSync(path.join(__dirname, '../../migrations/0047_pan_membership_lifecycle_notice.sql'), 'utf8')
  assert.match(billing, /renewalReminder/)
  assert.match(dashboard, /查看套餐与续费/)
  assert.match(settings, /管理员通知邮箱/)
  assert.match(backend, /seven_days/)
  assert.match(backend, /three_days/)
  assert.match(backend, /expire_memberships_once/)
  assert.match(backend, /order_paid_admin/)
  assert.match(storage, /membership_expired_to_public/)
  assert.match(storage, /会员已续期，取消普通存储迁移/)
  assert.match(migration, /pan_order_mail_notice/)
  assert.match(migration, /historical/)
})

test('password bytes and internal redirects follow account boundaries', () => {
  const account = source('api/pan-account.ts', {
    axios: {}, '@/utils/auth': {}, './pan': {}
  }, { TextEncoder })
  assert.equal(account.validPassword('short'), false)
  assert.equal(account.validPassword('a'.repeat(12)), true)
  assert.equal(account.validPassword('汉'.repeat(24)), true)
  assert.equal(account.validPassword('汉'.repeat(25)), false)
  for (const target of ['https://example.com', '//example.com', '/\\example.com', '/login', '/reset-password', null]) {
    assert.equal(account.safeAccountRedirect(target), '/index')
  }
  assert.equal(account.safeAccountRedirect('/pan/files?status=trash'), '/pan/files?status=trash')
})

test('sidebar navigation groups management and personal tools without changing links', () => {
  const navigation = source('utils/navigation.ts')
  const hidden = { path: '/hidden', hidden: true }
  const dashboard = { path: '', children: [{ path: '/index', meta: { title: '个人概览', navigationSection: 'personal' } }] }
  const personal = { path: '/pan/files', meta: { navigationSection: 'personal' } }
  const management = { path: '/manage/files', meta: { navigationSection: 'management' } }
  const userManagement = { path: '/manage/users', meta: { navigationSection: 'management' } }
  const system = { path: '/system', meta: { title: '系统管理' }, children: [{ path: 'role', meta: { title: '角色管理' } }] }
  const arranged = navigation.arrangeSidebarRoutes([hidden, dashboard, personal, management, userManagement, system])
  assert.deepEqual(Array.from(arranged, route => route.path), [
    '/hidden', navigation.MANAGEMENT_DASHBOARD_PATH, '/__sidebar_content__', '/manage/users', '/system', navigation.ACCOUNT_DIVIDER_PATH, '', '/pan/upload', '/pan/files'
  ])
  assert.equal(arranged[2].children[0].meta.title, '文件管理')
  assert.equal(arranged[3].meta.title, '用户管理')
  assert.equal(arranged[4].children.at(-1).meta.title, '角色管理')
  assert.equal(arranged[5].meta.title, '我的账号')
  assert.equal(arranged[5].meta.navigationDivider, true)
  assert.equal(arranged[6].children[0].meta.title, '仪表盘')
  assert.equal(arranged[6].children[0].meta.icon, 'dashboard')
  assert.equal(arranged[7].query, '{"accelerate":"1"}')
  assert.equal(arranged[7].meta.title, '文件上传')
  assert.equal(arranged[8].meta.title, '文件管理')
  assert.deepEqual(Array.from(navigation.arrangeSidebarRoutes([hidden, dashboard, personal]), route => route.path), [
    '/hidden', '', '/pan/upload', '/pan/files'
  ])
  assert.deepEqual(Array.from(navigation.arrangeSidebarRoutes([management]), route => route.path), [navigation.MANAGEMENT_DASHBOARD_PATH, '/__sidebar_content__'])
})

test('requested management and account routes are first-level sidebar items', () => {
  const navigation = source('utils/navigation.ts')
  const management = path => ({ path, meta: { navigationSection: 'management' } })
  const personal = path => ({ path, meta: { navigationSection: 'personal' } })
  const system = { path: '/system', meta: { title: '系统管理' }, children: [{ path: 'settings', meta: { title: '系统配置' } }] }
  const arranged = navigation.arrangeSidebarRoutes([
    management('/manage/users'), management('/manage/accounts'), management('/manage/storage'), management('/manage/billing'), management('/manage/paid'), system,
    personal('/pan/files'), personal('/pan/recycle'), personal('/pan/shares'), personal('/pan/billing'), personal('/pan/paid'), personal('/pan/appeals'), personal('/pan/account')
  ])
  const paths = Array.from(arranged, route => route.path)
  for (const path of ['/manage/users', '/manage/storage', '/manage/billing', '/manage/paid', '/pan/upload', '/pan/files', '/pan/recycle', '/pan/shares', '/pan/billing', '/pan/paid', '/pan/appeals', '/pan/account']) {
    assert.ok(paths.includes(path), `${path} should be first-level`)
  }
  assert.ok(!paths.includes('/manage/accounts'), 'the duplicate site settings entry should be merged into system settings')
  assert.ok(!paths.includes('/__sidebar_personal_files__'))
  assert.ok(!paths.includes('/__sidebar_personal_account__'))
  assert.equal(system.children[0].meta.title, '系统配置')
})

test('user management is reason-free, self-manageable and identity-first', () => {
  const users = fs.readFileSync(path.join(__dirname, '../src/views/manage/users.vue'), 'utf8')
  const api = fs.readFileSync(path.join(__dirname, '../src/api/pan-operations.ts'), 'utf8')
  const backend = fs.readFileSync(path.join(__dirname, '../../src/pan_operations.rs'), 'utf8')
  assert.doesNotMatch(users, /label="操作原因"/)
  assert.match(users, /person\.nickName\|\|person\.userName/)
  assert.match(users, /<el-avatar/)
  assert.match(users, /avatarColor/)
  assert.match(users, /identity-avatar/)
  assert.match(users, /label="存储空间"/)
  assert.match(users, /临时空间/)
  assert.match(users, /长期空间/)
  assert.match(users, /无需填写理由/)
  assert.match(users, /person\.userId!==1\|\|isSelf\(person\)/)
  assert.match(users, /当前登录账号不能停用自己/)
  assert.doesNotMatch(api, /resetOperationsPassword[^\n]+reason/)
  assert.doesNotMatch(api, /adjustOperationsBalance[^\n]+reason/)
  assert.match(backend, /fn user_reason/)
  assert.match(backend, /"管理员操作"\.into\(\)/)
  assert.match(backend, /\(uid==1\|\|uid==a\.id\(\)\)&&!a\.admin\(\)/)
  assert.match(backend, /不能停用当前登录的管理员账号/)
  assert.equal((backend.match(/SELECT CAST\(user_id AS SIGNED\) FROM sys_user WHERE user_id=\?/g) || []).length, 3)
  assert.doesNotMatch(backend, /Option<i64>=sqlx::query_scalar\("SELECT user_id FROM sys_user/)
  assert.match(backend, /q1\.qlogo\.cn\/g\?b=qq&nk=/)
  const accounts = fs.readFileSync(path.join(__dirname, '../../src/pan_accounts.rs'), 'utf8')
  assert.match(accounts, /fn oauth_avatar/)
  assert.match(accounts, /\["faceimg","avatar","headimgurl"\]/)
  assert.match(accounts, /COALESCE\(avatar,''\)=''/)
  assert.match(fs.readFileSync(path.join(__dirname, '../src/store/modules/user.ts'), 'utf8'), /generatedAvatar/)
  assert.match(fs.readFileSync(path.join(__dirname, '../src/utils/avatar.ts'), 'utf8'), /#3973C6/)
  const storage = fs.readFileSync(path.join(__dirname, '../../src/pan_storage.rs'), 'utf8')
  assert.match(storage, /SELECT migration_id,CONVERT\(file_id USING utf8mb4\),CAST\(user_id AS SIGNED\),CONVERT\(target_pool USING utf8mb4\),attempts/)
})

test('file management identifies uploaders by nickname and explicit ID', () => {
  const files = fs.readFileSync(path.join(__dirname, '../src/views/pan/files/index.vue'), 'utf8')
  const backend = fs.readFileSync(path.join(__dirname, '../../src/pan_files.rs'), 'utf8')
  assert.match(files, /label="上传者"/)
  assert.match(files, /uploaderName/)
  assert.match(files, /ID: /)
  assert.doesNotMatch(files, />用户 \{\{ file\.userId/)
  assert.match(backend, /uploaderName/)
  assert.match(backend, /nick_name/)
})

test('mobile navbar keeps an accessible light and dark theme switch', () => {
  const navbar = fs.readFileSync(path.join(__dirname, '../src/layout/components/Navbar.vue'), 'utf8')
  const desktopOnly = navbar.match(/<template v-if="appStore\.device !== 'mobile'">([\s\S]*?)<\/template>/)?.[1] || ''
  assert.match(navbar, /aria-label="切换白天和夜间模式"/)
  assert.doesNotMatch(desktopOnly, /theme-switch-wrapper/)
})

test('system settings contains the former standalone site settings features', () => {
  const settings = fs.readFileSync(path.join(__dirname, '../src/views/system/settings/index.vue'), 'utf8')
  assert.match(settings, /<account-settings embedded \/>/)
  assert.match(settings, /登录、联络与模板/)
  assert.match(settings, /background: var\(--el-bg-color\)/)
  assert.match(settings, /\.el-form-item__label/)
})

test('portal URLs accept relative and exact same-origin links only over HTTP', () => {
  const portal = source('portal/api.ts', {
    '@/utils/auth': { getToken: () => '' },
    '@/utils/pan-time': { formatPanTime: () => 'time' }
  }, { URL, location: { origin: 'http://127.0.0.1:18080' }, AbortSignal, DOMException, TextDecoder, TextEncoder })
  assert.equal(portal.safeUrl('/v/file-id?token=one'), '/v/file-id?token=one')
  assert.equal(portal.safeUrl('http://127.0.0.1:18080/v/file-id?token=one'), '/v/file-id?token=one')
  assert.equal(portal.safeUrl('https://cdn.example.com/file'), 'https://cdn.example.com/file')
  for (const unsafe of ['//evil.example/file', 'http://evil.example/file', 'javascript:alert(1)', 'https://user:pass@example.com/file']) {
    assert.equal(portal.safeUrl(unsafe), '')
  }
})

test('public content preflight accepts a signed remote handoff without probing R2 twice', async () => {
  let options
  const portal = source('portal/api.ts', {
    '@/utils/auth': { getToken: () => '' },
    '@/utils/pan-time': { formatPanTime: () => 'time' }
  }, { URL, location: { origin: 'https://pan.example' }, AbortSignal, DOMException, TextDecoder, TextEncoder,
    fetch: async (_, value) => { options = value; return { type: 'opaqueredirect', status: 0, ok: false } } })
  await portal.checkContent('a'.repeat(32), true)
  assert.equal(options.method, 'HEAD')
  assert.equal(options.redirect, 'manual')
})

test('Pan timestamps keep UTC storage semantics and expose a layout-safe timezone label', () => {
  const time = source('utils/pan-time.ts', {}, { Date, Intl })
  assert.equal(time.panUtcDate('2026-09-05T19:51:00').toISOString(), '2026-09-05T19:51:00.000Z')
  assert.equal(time.panUtcDate('2026-09-05T19:51:00Z').toISOString(), '2026-09-05T19:51:00.000Z')
  assert.equal(time.formatPanTime('2026-09-05T19:51:00'), '2026-09-06 03:51:00')
  assert.equal(time.panTimeZone, 'UTC+8')
  assert.equal(time.formatPanTime('not-a-date'), '—')
})

test('management file details are centered, previewable and offer sequential review actions', () => {
  const detail = fs.readFileSync(path.join(__dirname, '../src/components/ManagementFileDetail.vue'), 'utf8')
  const files = fs.readFileSync(path.join(__dirname, '../src/views/pan/files/index.vue'), 'utf8')
  const summary = fs.readFileSync(path.join(__dirname, '../src/components/SecuritySummary.vue'), 'utf8')
  assert.match(detail, /<el-dialog[^>]+align-center[^>]+append-to-body/)
  assert.match(detail, /<video[^>]+controls/)
  assert.match(detail, /<audio[^>]+controls/)
  assert.match(detail, /<iframe/)
  assert.match(detail, /watch\(\[visible,\(\)=>props\.file\?\.fileId,canReview,canReadScans\]/)
  assert.match(detail, /void loadPreview\(\)/)
  assert.doesNotMatch(detail, /<el-button[^>]*>\s*加载预览\s*<\/el-button>/)
  assert.match(detail, /独立的管理审查权限/)
  assert.match(detail, /<span>对外访问<\/span>/)
  assert.doesNotMatch(detail, /<span>可见范围<\/span>/)
  assert.match(detail, /解封 \/ 人工通过/)
  assert.match(files, /ManagementFileDetail/)
  assert.match(files, /'is-management': management/)
  assert.match(files, /desktop-table \.el-table__cell/)
  assert.match(files, /重新检测（排队）/)
  assert.match(files, /将按顺序处理/)
  assert.match(files, /if\(value==='approve'\)\{void quickApprove\(file\);return\}/)
  assert.match(files, /操作说明（选填）/)
  assert.doesNotMatch(files, /reviewConfirm/)
  assert.doesNotMatch(files, /我已人工核对文件内容并确认允许访问/)
  assert.match(summary, /moderationQueueText/)
  assert.match(summary, /可能有风险，需进一步确认/)
  assert.doesNotMatch(summary, /<el-popover/)
})

test('management text review is range-bounded and rejects disguised binary files', () => {
  const helper = source('utils/review-text-preview.ts', {}, { Uint8Array, TextDecoder })
  const api = fs.readFileSync(path.join(__dirname, '../src/api/pan-moderation.ts'), 'utf8')
  const detail = fs.readFileSync(path.join(__dirname, '../src/components/ManagementFileDetail.vue'), 'utf8')
  const plain = helper.inspectReviewText(new Uint8Array(Buffer.from('hello\nworld', 'utf8')), false)
  assert.equal(plain.binary, false)
  assert.equal(plain.text, 'hello\nworld')
  const binary = helper.inspectReviewText(new Uint8Array([8, 3, 0, 0, 18, 0, 1, 2, 0, 31, 4, 0]), true)
  assert.equal(binary.binary, true)
  assert.equal(binary.text, '')
  assert.equal(helper.REVIEW_TEXT_PREVIEW_LIMIT, 128 * 1024)
  assert.match(api, /Range: `bytes=0-\$\{REVIEW_TEXT_PREVIEW_LIMIT - 1\}`/)
  assert.match(api, /response\.status !== 206/)
  assert.match(api, /declared !== Number\(range\[1\]\) \+ 1/)
  assert.match(api, /bytes\.byteLength > REVIEW_TEXT_PREVIEW_LIMIT/)
  assert.match(detail, /kind === 'text' && textLoaded/)
  assert.match(detail, /检测到二进制内容，已停止文本渲染/)
  assert.match(detail, /previewController\?\.abort\(\)/)
  assert.doesNotMatch(detail, /<iframe v-else /)
})

test('moderation reuses inline preview and permits one-click file approval', () => {
  const moderation = fs.readFileSync(path.join(__dirname, '../src/views/pan/moderation/index.vue'), 'utf8')
  const backend = fs.readFileSync(path.join(__dirname, '../../src/pan_moderation.rs'), 'utf8')
  assert.match(moderation, /ManagementFileDetail/)
  assert.match(moderation, />预览<\/el-button>/)
  assert.match(moderation, />详情页<\/el-button>/)
  assert.match(moderation, /`\/f\/\$\{encodeURIComponent\(file\.fileId\)\}`/)
  assert.match(moderation, /quickReview\(file, 'approve'\)/)
  assert.doesNotMatch(moderation, /我已核对文件内容/)
  assert.match(moderation, /操作说明（选填）/)
  assert.match(backend, /管理员人工通过/)
  assert.match(fs.readFileSync(path.join(__dirname, '../../src/pan_moderation_policy.txt'), 'utf8'), /语音转写无法证明其他声音/)
  assert.match(fs.readFileSync(path.join(__dirname, '../../src/pan_moderation_policy.txt'), 'utf8'), /evidenceQuotes/)
  assert.match(backend, /duration_distributed_30_second_samples_v2/)
  assert.match(backend, /INSPECTION_TIMEOUT_SECONDS:u64=300/)
  assert.match(backend, /MODERATION_FILE_TIMEOUT_SECONDS:u64=1200/)
})

test('images and playable media share online links', () => {
  const { onlineMediaKind, uploadOnlineUrl } = source('utils/pan-media.ts')
  const url = 'https://cdn.example.com/v/test'
  assert.equal(onlineMediaKind('MP4'), 'video')
  assert.equal(onlineMediaKind('flac'), 'audio')
  assert.equal(onlineMediaKind('PNG'), 'image')
  for (const name of ['test.mp4', 'demo.MOV', '录音.1.m4a', 'test.opus', 'test.PNG', 'a.jpg', 'a.jpeg', 'a.webp', 'a.gif', 'a.bmp', 'a.avif', 'a.svg']) {
    assert.equal(uploadOnlineUrl(name, url), url)
    assert.equal(uploadOnlineUrl(name, null), null)
  }
  for (const name of ['test.apk', 'test.png.exe', 'test.pdf', 'test.md', 'test.pptx', 'demo.mp4.zip', 'mp3', 'README']) {
    assert.equal(uploadOnlineUrl(name, url), null)
  }
})

test('file management mobile actions, link labels and upload wording are unambiguous', () => {
  const files = fs.readFileSync(path.join(__dirname, '../src/views/pan/files/index.vue'), 'utf8')
  const links = fs.readFileSync(path.join(__dirname, '../src/views/pan/files/LinkDialog.vue'), 'utf8')
  const upload = fs.readFileSync(path.join(__dirname, '../src/portal/GuestUpload.vue'), 'utf8')
  assert.match(files, /'我的文件'/)
  assert.match(files, /全选本页/)
  assert.match(files, /togglePageSelection/)
  assert.match(links, /私密：仅自己可访问/)
  assert.doesNotMatch(links, /获授权管理员可访问/)
  assert.match(links, /v-if="onlineUrl" label="文件在线链接"/)
  assert.match(links, /v-if="downloadUrl" label="文件下载链接"/)
  assert.match(links, /文件详情页链接/)
  assert.match(links, /:disabled="info\.visibilityLocked"/)
  assert.match(links, /免费存储的文件固定公开展示/)
  assert.match(upload, /fastHost \? '账号高速上传' : '账号上传'/)
  assert.match(upload, /preset\.visibility='public'/)
  assert.match(upload, /v-if="memberPaid"/)
  assert.match(upload, /审核通过后固定公开展示/)
})

test('rare format search is explicit, bounded and configurable', () => {
  const moderation = fs.readFileSync(path.join(__dirname, '../src/views/pan/moderation/index.vue'), 'utf8')
  const backend = fs.readFileSync(path.join(__dirname, '../../src/pan_moderation.rs'), 'utf8')
  assert.match(moderation, /v-model="provider\.webSearch"/)
  assert.match(backend, /provider\["webSearch"\]==true&&rare_format/)
  assert.match(backend, /\{"type":"web_search"\}/)
  assert.match(backend, /web_search_options/)
  assert.match(fs.readFileSync(path.join(__dirname, '../../src/pan_moderation_policy.txt'), 'utf8'), /不访问其中的网址/)
})

test('fast upload uses the public route, preserves handoff state and displays compliance guidance', () => {
  const upload = fs.readFileSync(path.join(__dirname, '../src/portal/Upload.vue'), 'utf8')
  const guestUpload = fs.readFileSync(path.join(__dirname, '../src/portal/GuestUpload.vue'), 'utf8')
  const files = fs.readFileSync(path.join(__dirname, '../src/views/pan/files/index.vue'), 'utf8')
  const authSource = fs.readFileSync(path.join(__dirname, '../src/utils/auth.ts'), 'utf8')
  const transfer = fs.readFileSync(path.join(__dirname, '../src/utils/pan-transfer.ts'), 'utf8')
  assert.match(upload, /await fastUploadUrl\(\)/)
  assert.match(files, /await fastUploadUrl\(\)/)
  assert.match(transfer, /new URL\('\/upload', base\)/)
  assert.match(transfer, /fragment\.set\('upload-grant', await requestGrant\('grant', mainToken\)\)/)
  assert.doesNotMatch(transfer, /fragment\.set\('upload-session'/)
  assert.match(authSource, /\^\\\/upload\\\/\?\$\/\.test\(location\.pathname\)/)
  assert.match(upload, /请勿上传违法/)
  assert.match(upload, /泄露隐私或含恶意程序/)
  assert.match(guestUpload, /accountBase/)
  assert.match(guestUpload, /siteBaseUrl/)
  const backend = fs.readFileSync(path.join(__dirname, '../../src/main.rs'), 'utf8')
  const publicShell = fs.readFileSync(path.join(__dirname, '../../src/pan_public.rs'), 'utf8')
  assert.match(backend, /route\("\/admin\/fast-upload", get/)
  assert.doesNotMatch(publicShell, /打开我的网盘/)
  assert.match(publicShell, /重新加载页面/)
  const panApi = fs.readFileSync(path.join(__dirname, '../src/api/pan.ts'), 'utf8')
  assert.match(panApi, /VITE_APP_BASE_API \|\| '\/api'/)
})

test('management file list never auto-redirects to the upload host', () => {
  const files = fs.readFileSync(path.join(__dirname, '../src/views/pan/files/index.vue'), 'utf8')
  const navigation = fs.readFileSync(path.join(__dirname, '../src/utils/navigation.ts'), 'utf8')
  assert.match(navigation, /query: '\{"accelerate":"1"\}'/)
  assert.doesNotMatch(files, /route\.query\.accelerate === '1'/)
  assert.doesNotMatch(files, /scheduleFastReturn/)
})

test('upload-only host is restricted and R2 delivery is allowed by the portal CSP', () => {
  const portal = fs.readFileSync(path.join(__dirname, '../src/portal/main.ts'), 'utf8')
  const upload = fs.readFileSync(path.join(__dirname, '../src/portal/Upload.vue'), 'utf8')
  const publicShell = fs.readFileSync(path.join(__dirname, '../../src/pan_public.rs'), 'utf8')
  const transfer = fs.readFileSync(path.join(__dirname, '../../src/pan_transfer.rs'), 'utf8')
  assert.match(portal, /dataset\.uploadHost === location\.hostname/)
  assert.match(portal, /to\.path !== '\/upload'/)
  assert.doesNotMatch(upload, /await openFastUpload\(\)\}\)/)
  assert.match(publicShell, /frame-src \{origins\}/)
  assert.match(transfer, /RUSTPAN_R2_DELIVERY_URL/)
})

test('moderation derives bounded media and document evidence before AI review', () => {
  const moderation = fs.readFileSync(path.join(__dirname, '../../src/pan_moderation.rs'), 'utf8')
  assert.match(moderation, /duration_distributed/)
  assert.match(moderation, /audio\/transcriptions/)
  assert.match(moderation, /pdftotext/)
  assert.match(moderation, /pdftoppm/)
  assert.match(moderation, /xml_visible_text/)
})

test('historical retention approvals remain visibly cautionary', () => {
  const summary = fs.readFileSync(path.join(__dirname, '../src/components/SecuritySummary.vue'), 'utf8')
  const moderation = fs.readFileSync(path.join(__dirname, '../../src/pan_moderation.rs'), 'utf8')
  const storage = fs.readFileSync(path.join(__dirname, '../../src/pan_storage.rs'), 'utf8')
  assert.match(summary, /下载和打开前请确认文件来源可靠/)
  assert.match(summary, /historicalRetentionWarning/)
  assert.match(moderation, /historical-retention/)
  assert.match(storage, /f\.created_at>='2025-06-01 00:00:00'/)
})

test('preview uses the verified encoding and never renders undecodable bytes', () => {
  const helper = source('utils/review-text-preview.ts', {}, { Uint8Array, TextDecoder })
  const profile = { kind: 'text', encoding: 'gb18030', status: 'ready', source: 'ai' }
  assert.equal(helper.inspectReviewText(new Uint8Array([0xd6,0xd0,0xce,0xc4]), false, profile).text, '中文')
  assert.equal(helper.inspectReviewText(new Uint8Array([0xa4,0xa4,0xa4,0xe5]), false, { ...profile, encoding: 'big5' }).text, '中文')
  assert.equal(helper.inspectReviewText(new Uint8Array([0xff,0xfe,0x2d,0x4e,0x87,0x65]), false).text, '中文')
  const table = '| a | b |\n|---|---|\n| + | ✓ |\n'
  assert.equal(helper.inspectReviewText(new Uint8Array(Buffer.from(table)), false).text, table)
  const utf8 = Buffer.from('中文正文')
  assert.equal(helper.inspectReviewText(new Uint8Array(utf8.subarray(0, utf8.length - 1)), true, { ...profile, encoding: 'utf-8' }).text, '中文正')
  assert.equal(helper.inspectReviewText(new Uint8Array([0xd6,0xd0]), false, { ...profile, encoding: 'https://untrusted/parser' }).binary, true)
  assert.equal(helper.inspectReviewText(new Uint8Array([0x61]), false, { ...profile, status: 'unreadable' }).binary, true)
  assert.equal(helper.inspectReviewText(new Uint8Array(Array.from({length:4096}, (_, i) => i % 256)), false).binary, true)
})


test('Markdown preview renders document structure while rejecting executable markup', async () => {
  const { default: MarkdownIt } = await import('markdown-it')
  const helper = source('utils/render-markdown.ts', { 'markdown-it': { default: MarkdownIt } })
  const html = helper.renderMarkdown('# 标题\n\n**重点**\n\n> 引用\n\n- 项目\n\n| 句子 | 含义 |\n| --- | --- |\n| 本です | 是书 |\n\n```js\nconsole.log(1)\n```')
  for (const tag of ['h1', 'strong', 'blockquote', 'ul', 'table', 'code']) assert.match(html, new RegExp('<' + tag + '(?:>| )'))
  const hostile = helper.renderMarkdown('<script>alert(1)</script>\n<img src=x onerror=alert(1)>\n\n[click](javascript:alert%281%29)\n\n![tracking](https://example.com/track)')
  assert.doesNotMatch(hostile, /<script|<img|href="javascript:/)
  assert.match(hostile, /rel="noopener noreferrer nofollow"/)
  assert.match(hostile, /&lt;script&gt;/)
})
