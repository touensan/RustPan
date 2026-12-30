import { getToken } from '@/utils/auth'
import { panUtcDate } from '@/utils/pan-time'

export const shareDate = (value: string) => panUtcDate(value) || new Date(Number.NaN)
export interface ShareFile { deleted?: boolean; missing?: boolean; fileId: string; name: string; size: number; extension: string; visibility: string; securityStatus: string }
export interface PanShare { shareId: number; userId: number; code: string; title: string; description: string; status: 'active' | 'paused'; expiresAt: string | null; passwordRequired: boolean; fileCount: number; totalBytes: number; createdAt: string; updatedAt: string; url: string }
export interface ShareDetail extends PanShare { fileIds: string[]; files: ShareFile[] }
export interface ShareInput { title: string; description: string; fileIds: string[]; password?: string; clearPassword?: boolean; expiresAt: string | null; status: 'active' | 'paused' }
export interface PublicShareFile { fileId: string; name: string; size: number; extension: string; passwordRequired: boolean; priceCents: number; downloadUrl: string }
export interface PublicShareData { share: { title: string; description: string; code: string; passwordRequired: boolean; expiresAt: string | null; fileCount: number; totalBytes: number; priceCents: number; url: string }; unlocked: boolean; files: PublicShareFile[] }
export interface ZipJob { jobId: string; status: 'queued' | 'processing' | 'completed' | 'failed' | 'canceled' | 'expired'; progress?: number; fileCount?: number; totalBytes?: number; zipBytes?: number; error?: string; expiresAt: string; downloadUrl?: string; pollUrl?: string }
export class ShareError extends Error { constructor(message: string, public status = 0) { super(message) } }
const messageForStatus = (status: number) => ({ 401: '提取码或登录授权已过期，请重新验证', 402: '部分文件需要单独购买下载授权', 403: '当前账号没有此项操作权限', 404: '分享、任务或文件不存在，或已停止访问', 410: '分享、文件或压缩包已过期或被删除', 423: '文件尚未通过审核，暂时无法下载', 429: '操作频繁，请稍后重试' } as Record<number, string>)[status] || '操作未完成，请稍后重试'
async function request<T>(endpoint: string, method = 'GET', body?: unknown, authenticated = true): Promise<T> {
  let response: Response
  try { response = await fetch(`${import.meta.env.VITE_APP_BASE_API || '/api'}/pan/${endpoint}`, { method, credentials: 'same-origin', signal: AbortSignal.timeout(30000), headers: { 'Content-Type': 'application/json', ...(authenticated ? { Authorization: `Bearer ${getToken() || ''}` } : {}) }, ...(body === undefined ? {} : { body: JSON.stringify(body) }) }) }
  catch { throw new ShareError('连接失败或请求超时，请重试') }
  const result = await response.json().catch(() => null)
  if (!response.ok || result?.code !== 200) throw new ShareError(result?.msg || messageForStatus(response.status), response.status)
  return result.data
}
export const getShares = (params: { pageNum: number; pageSize: number; keyword: string; status: string; scope?: 'all' }) => request<{ rows: PanShare[]; total: number }>(`shares?${new URLSearchParams(Object.entries(params).map(([k, v]) => [k, String(v)]))}`)
export const getShare = (id: string) => request<ShareDetail>(`shares/${encodeURIComponent(id)}`)
export const saveShare = (id: string | undefined, body: ShareInput) => request<PanShare>(id ? `shares/${encodeURIComponent(id)}` : 'shares', id ? 'PUT' : 'POST', body)
export const deleteShare = (id: string) => request<unknown>(`shares/${encodeURIComponent(id)}`, 'DELETE')
export const getPublicShare = (code: string) => request<PublicShareData>(`public/shares/${encodeURIComponent(code)}`, 'GET', undefined, false)
export const unlockShare = (code: string, password: string) => request<unknown>(`public/shares/${encodeURIComponent(code)}/unlock`, 'POST', { code: password }, false)
export const createZip = (fileIds: string[], shareCode?: string) => request<ZipJob>(shareCode ? `public/shares/${encodeURIComponent(shareCode)}/zip` : 'zip', 'POST', { fileIds }, !shareCode)
export const getZip = (id: string, publicAccess = false) => request<ZipJob>(`zip/${encodeURIComponent(id)}`, 'GET', undefined, !publicAccess)
export const cancelZip = (id: string, publicAccess = false) => request<unknown>(`zip/${encodeURIComponent(id)}`, 'DELETE', undefined, !publicAccess)

// A job cookie is restricted to this job and bound to the original session or
// public share grant. Download remains a native stream; no large Blob buffer.
export async function streamDownload(path: string, name: string) {
  const url = new URL(path, location.origin)
  if (url.origin !== location.origin || !/^\/api\/pan\/(zip\/[a-zA-Z0-9_-]+\/download|public\/shares\/[a-zA-Z0-9_-]+\/files\/[a-f0-9]+\/download)$/.test(url.pathname)) throw new ShareError('下载地址无效，请重新加载')
  const response = await fetch(url.href, { method: 'HEAD', credentials: 'same-origin', cache: 'no-store', signal: AbortSignal.timeout(30000) }).catch(() => { throw new ShareError('无法连接下载服务，请重试') })
  if (!response.ok) throw new ShareError(messageForStatus(response.status), response.status)
  const link = document.createElement('a'); link.href = url.href; link.download = name; link.referrerPolicy = 'no-referrer'; document.body.appendChild(link); link.click(); link.remove()
}
