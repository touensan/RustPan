export const ACCOUNT_DIVIDER_PATH = '/__rustpan_account_divider__'
export const MANAGEMENT_DASHBOARD_PATH = '/manage/dashboard'

const routePath = (route: any) => {
  let path = String(route?.path || '')
  if ((path === '/' || path === '') && Array.isArray(route?.children) && route.children.length === 1) path = String(route.children[0]?.path || path)
  return path && !path.startsWith('/') ? `/${path}` : path
}

function relabel(route: any, title: string, icon: string): any {
  const copy = { ...route, meta: { ...(route.meta || {}), title, icon } }
  if (Array.isArray(route.children)) {
    copy.children = route.children.map((child: any, index: number) => index === 0
      ? { ...child, meta: { ...(child.meta || {}), title, icon } }
      : child)
  }
  return copy
}

function group(path: string, title: string, icon: string, children: any[], section: string): any {
  return {
    path,
    name: `RustPanSidebar${path.replace(/\W/g, '')}`,
    alwaysShow: true,
    redirect: 'noRedirect',
    meta: { title, icon, navigationSection: section },
    children
  }
}

function navigationSection(route: any): string | undefined {
  if (route?.meta?.navigationSection) return route.meta.navigationSection
  return route?.children?.find((child: any) => !child.hidden)?.meta?.navigationSection
}

export function arrangeSidebarRoutes(routes: any[]): any[] {
  const hidden: any[] = []
  const management: any[] = []
  const personal: any[] = []

  for (const route of routes) {
    if (route?.meta?.navigationDivider) continue
    if (route?.hidden) hidden.push(route)
    else if (navigationSection(route) === 'personal') personal.push(route)
    else management.push(route)
  }

  const dashboard = management.length ? [{
    path: MANAGEMENT_DASHBOARD_PATH,
    name: 'RustPanManagementDashboardLink',
    meta: { title: '管理首页', icon: 'dashboard', navigationSection: 'management' }
  }] : []

  const take = (source: any[], paths: string[]) => paths.map(path => source.find(route => routePath(route) === path)).filter(Boolean)
  const managementUsed = new Set(['/manage/files', '/manage/shares', '/manage/moderation', '/manage/users', '/manage/accounts', '/manage/storage', '/manage/billing', '/manage/paid', '/manage/traffic', '/manage/audit'])
  const systemRoute = management.find(route => routePath(route) === '/system')
  const managementCore = take(management, ['/manage/files', '/manage/shares', '/manage/moderation']).map((route, index) => relabel(route, ['文件管理', '分享管理', '安全审核'][index], ['documentation', 'link', 'validCode'][index]))
  const userManagement = take(management, ['/manage/users']).map(route => relabel(route, '用户管理', 'user'))
  const businessManagement = take(management, ['/manage/storage', '/manage/billing', '/manage/paid']).map((route, index) => relabel(route, ['存储管理', '套餐管理', '付费管理'][index], ['server', 'shopping', 'money'][index]))
  const operations = take(management, ['/manage/traffic', '/manage/audit']).map((route, index) => relabel(route, ['运营统计', '操作审计'][index], ['chart', 'log'][index]))
  const system = systemRoute ? [{ ...systemRoute, meta: { ...(systemRoute.meta || {}), title: '系统管理', icon: 'system' }, alwaysShow: true }] : []
  const managementOther = management.filter(route => !managementUsed.has(routePath(route)) && route !== systemRoute)
  const managementMenu = [
    ...dashboard,
    ...(managementCore.length ? [group('/__sidebar_content__', '文件与分享', 'documentation', managementCore, 'management')] : []),
    ...userManagement,
    ...system,
    ...businessManagement,
    ...(operations.length ? [group('/__sidebar_operations__', '运营数据', 'chart', operations, 'management')] : []),
    ...managementOther
  ]

  const personalUsed = new Set(['/index', '/pan/upload', '/pan/files', '/pan/recycle', '/pan/shares', '/pan/offline', '/pan/api', '/pan/statistics', '/pan/billing', '/pan/paid', '/pan/appeals', '/pan/account'])
  const personalDashboard = take(personal, ['/index']).map(route => relabel(route, '仪表盘', 'dashboard'))
  const sourceFilesRoute = personal.find(route => routePath(route) === '/pan/files')
  const uploadRoute = sourceFilesRoute ? {
    path: '/pan/upload',
    name: 'RustPanUploadLink',
    query: '{"accelerate":"1"}',
    meta: { title: '文件上传', icon: 'upload', navigationSection: 'personal' }
  } : undefined
  const personalFiles = [
    ...(uploadRoute ? [uploadRoute] : []),
    ...take(personal, ['/pan/files', '/pan/recycle', '/pan/shares']).map((route, index) => relabel(route, ['文件管理', '文件回收', '分享管理'][index], ['documentation', 'time', 'link'][index]))
  ]
  const personalServices = take(personal, ['/pan/offline', '/pan/api', '/pan/statistics']).map((route, index) => relabel(route, ['离线任务', '开放接口', '使用统计'][index], ['download', 'link', 'chart'][index]))
  const personalAccount = take(personal, ['/pan/billing', '/pan/paid', '/pan/appeals', '/pan/account']).map((route, index) => relabel(route, ['套餐余额', '付费收益', '文件申诉', '账号设置'][index], ['shopping', 'money', 'message', 'user'][index]))
  const personalOther = personal.filter(route => !personalUsed.has(routePath(route)))
  const personalMenu = [
    ...personalDashboard,
    ...personalFiles,
    ...(personalServices.length ? [group('/__sidebar_personal_services__', '服务中心', 'link', personalServices, 'personal')] : []),
    ...personalAccount,
    ...personalOther
  ]

  if (!personal.length) return hidden.concat(managementMenu)
  if (!management.length) return hidden.concat(personalMenu)
  return hidden.concat(managementMenu, [{
    path: ACCOUNT_DIVIDER_PATH,
    name: 'RustPanAccountDivider',
    meta: { title: '我的账号', navigationDivider: true }
  }], personalMenu)
}
