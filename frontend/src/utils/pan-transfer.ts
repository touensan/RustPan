// Acceleration URLs come only from the authenticated operator's verified server configuration.
// Never read a transfer destination from a page URL, upload ticket or browser storage.
let until = 0
let configured = { uploadBaseUrl: '', downloadBaseUrl: '', siteBaseUrl: '' }
let loading: Promise<typeof configured> | undefined
export async function transferConfig(): Promise<typeof configured> {
  if (Date.now() < until) return configured
  if (loading) return loading
  loading = (async () => {
    try {
      const response = await fetch('/api/pan/transfer/config', { credentials: 'omit', signal: AbortSignal.timeout(5000) })
      if (!response.ok) return configured
      const value = await response.json()
      const clean = (raw: unknown) => {
        if (typeof raw !== 'string' || !raw) return ''
        const url = new URL(raw)
        if (url.username || url.password || url.search || url.hash || url.pathname !== '/' || (url.protocol !== 'https:' && url.origin !== location.origin)) return ''
        return url.origin
      }
      return { uploadBaseUrl: clean(value?.data?.uploadBaseUrl), downloadBaseUrl: clean(value?.data?.downloadBaseUrl), siteBaseUrl: clean(value?.data?.siteBaseUrl) || location.origin }
    } catch { return configured }
  })()
  try { configured = await loading; until = Date.now() + 60000; return configured } finally { loading = undefined }
}
export async function uploadBase(): Promise<string> { const value = (await transferConfig()).uploadBaseUrl; return value === location.origin ? '' : value }
import { getToken, takeUploadHandoff } from './auth'


const uploadKey = 'rustpan.upload-grant.v1'
const partGrants = new Map<string, { expires: number; promise: Promise<string> }>()
const scoped = (value: string) => /^rpu_[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+$/.test(value)
let pageGrant = ''

export function fastUploadGrant(): string {
  return pageGrant
}

async function requestGrant(action: 'grant' | 'exchange', credential: string, uploadId?: string): Promise<string> {
  const response = await fetch(`/api/pan/transfer/upload-${action}`, {
    method: 'POST', credentials: 'omit', cache: 'no-store',
    headers: { Authorization: `Bearer ${credential}`, 'Content-Type': 'application/json' },
    body: JSON.stringify(uploadId ? { uploadId } : {}),
  })
  const value = await response.json()
  const token = String(value?.data?.token || '')
  if (!response.ok || value.code !== 200 || !scoped(token)) throw new Error(value?.msg || '无法取得高速上传凭证，请重新打开高速上传')
  return token
}

export async function initializeFastUpload(): Promise<void> {
  const handoff = takeUploadHandoff()
  const base = (await transferConfig()).uploadBaseUrl
  if (!base || base !== location.origin) return
  if (handoff) {
    // Drop a previous account's delegation before switching accounts on this tab.
    pageGrant = ''
    try { sessionStorage.removeItem(uploadKey) } catch { /* The current page can still upload. */ }
    pageGrant = await requestGrant('exchange', handoff)
    try { sessionStorage.setItem(uploadKey, pageGrant) } catch { /* The current page can still upload. */ }
  } else {
    try {
      const saved = sessionStorage.getItem(uploadKey) || ''
      if (scoped(saved)) pageGrant = saved
    } catch { /* Private browsing can disable session storage. */ }
  }
}

export async function fastUploadUrl(): Promise<URL> {
  const base = (await transferConfig()).uploadBaseUrl
  if (!base || base === location.origin) throw new Error('管理员尚未配置独立上传域名')
  const mainToken = getToken()
  const theme = document.documentElement.classList.contains('dark') ? 'dark' : 'light'
  const route = new URL('/upload', base)
  const fragment = new URLSearchParams({ 'upload-theme': theme })
  if (mainToken) fragment.set('upload-grant', await requestGrant('grant', mainToken))
  route.hash = fragment.toString()
  return route
}

export async function fastUploadPartGrant(uploadId: string): Promise<string> {
  const now = Date.now()
  for (const [id, grant] of partGrants) if (grant.expires <= now) partGrants.delete(id)
  const existing = partGrants.get(uploadId)
  if (existing) return existing.promise
  const proof = getToken()
  if (!proof) throw new Error('请先登录')
  const promise = requestGrant('grant', proof, uploadId).catch(error => { partGrants.delete(uploadId); throw error })
  partGrants.set(uploadId, { expires: now + 240_000, promise })
  return promise
}
