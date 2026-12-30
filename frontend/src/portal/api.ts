import { inspectReviewText, type PreviewProfile } from '@/utils/review-text-preview'
import type { PublicPanConfig } from '@/api/pan-account'
import type { SecuritySummary } from '@/api/pan'
import { getToken } from '@/utils/auth'
import { formatPanTime } from '@/utils/pan-time'
const portalPath = typeof location !== 'undefined' && typeof location.pathname === 'string' ? location.pathname : '/'
const portalHead = portalPath.split('/').filter(Boolean)[0] || ''
const portalLocale = new Set('zh-tw en ko jp fr it de ru pt es ar sv tr uk vi af sq am az bn bs bg my ca hr cs da nl et fil fi el gu ht he hi hu is id ga kn km lo lv lt mg ms ml mr mt ne no or fa pl pa ro sk sl sw th ta te ur cy'.split(' ')).has(portalHead) ? portalHead : 'zh'
export type PortalSite = PublicPanConfig & { site: PublicPanConfig['site'] & { icpNo?: string; copyright?: string }; contact: PublicPanConfig['contact'] & { contactQrUrl?: string } }
export interface PublicTraffic { historicalAccesses: number; historicalDownloads: number; historicalPreviews: number; completedDownloads: number; rangeRequests: number; previews: number; totalDownloads: number; historicalSource?: string | null; historicalDefinition: string; currentDefinition: string }
export interface StorageProfile {
  speedClass?: 'high_speed' | 'standard'
 poolKey: string; temporary: boolean; activityClass: 'active' | 'inactive' | 'long_term'; activityScore?: number; lastActivityAt?: string; deletionHint: string; estimatedDeletionAt?: string | null }
export interface PublicFile { previewProfile?: PreviewProfile | null; fileId: string; name: string; extension: string; kind?: 'image' | 'video' | 'audio' | 'document' | 'archive' | 'other'; size: number; createdAt: string; securityStatus?: string; contentAllowed?: boolean; referenceAllowed?: boolean; /** Compatibility mirrors; current queue data is nested under securitySummary.queue. */ queueAhead?: number | null; etaSeconds?: number | null; passwordRequired: boolean; priceCents: number; visibility: 'public' | 'hidden' | 'private' | 'paused'; accessScope: 'public' | 'privileged'; securitySummary?: SecuritySummary | null; storageProfile?: StorageProfile | null; uploadIp?: string | null; uploadIpLocation?: string; traffic: PublicTraffic; url: string; downloadUrl?: string | null; previewUrl?: string | null }
export interface CleanedFile { cleaned: true; file: { fileId: string; name: string; byteSize: number; reason: string; cleanedAt: string }; message: string }
export interface HomeData { rows: PublicFile[]; total: number; pageNum: number; pageSize: number; freePool: { name?: string; capacityBytes: number; usedBytes: number; activeCapacityBytes: number; inactiveCapacityBytes: number; activeUsedBytes: number; inactiveUsedBytes: number; cleanupEnabled: boolean; targetPercent: number; estimatedCleanupAt?: string | null; policy: string } }
export class PortalError extends Error { constructor(message: string, public status = 0) { super(message) } }
function requestSignal(signal?: AbortSignal): AbortSignal {
  return signal ? AbortSignal.any([signal, AbortSignal.timeout(30000)]) : AbortSignal.timeout(30000)
}
function rethrowAbort(failure: unknown): never {
  if (failure instanceof DOMException && failure.name === 'AbortError') throw failure
  throw new PortalError('连接失败，请检查网络后重试')
}
export async function request<T>(path: string, body?: unknown, signal?: AbortSignal): Promise<T> {
  let response: Response
  const token = getToken()
  try { response = await fetch(`/api/pan/${path}`, { credentials: 'same-origin', signal: requestSignal(signal), headers: { 'Content-Type': 'application/json', ...(token ? { Authorization: `Bearer ${token}` } : {}) }, ...(body === undefined ? {} : { method: 'POST', body: JSON.stringify(body) }) }) }
  catch (failure) { rethrowAbort(failure) }
  const json = await response.json().catch(() => null)
  if (!response.ok || json?.code !== 200) throw new PortalError(json?.msg || statusMessage(response.status), response.status)
  return json.data as T
}
export const getPortalSite = () => request<PortalSite>('site/config')
export const getPublicHome = (keyword: string, kind: string, status: string, sort: string, pageNum: number, pageSize: number, signal?: AbortSignal) => request<HomeData>(`public/home?${new URLSearchParams({ keyword, kind, status, sort, pageNum: String(pageNum), pageSize: String(pageSize) })}`, undefined, signal)
export const getPublicFile = (id: string, signal?: AbortSignal) => request<PublicFile | CleanedFile>(`public/files/${encodeURIComponent(id)}`, undefined, signal)
export async function translatePublicText(texts:string[],context='public_file'):Promise<string[]>{if(portalLocale==='zh'||!texts.length)return texts;try{const translated=(await request<{translations:string[]}>('public/translations',{language:portalLocale,context,texts})).translations;if(typeof window!=='undefined')(window as Window&{__rustpanRememberTranslations?:(sources:string[],translations:string[])=>void}).__rustpanRememberTranslations?.(texts,translated);return translated}catch{return texts}}
export const unlockFile = (id: string, code: string, signal?: AbortSignal) => request<{ unlocked: boolean; expiresIn: number }>(`public/files/${encodeURIComponent(id)}/unlock`, { code }, signal)
export function statusMessage(status: number): string { return ({ 401: '请输入正确的文件提取码', 402: '此文件需要购买下载授权', 403: '当前访问方式未获授权', 404: '文件不存在，或已停止公开访问', 410: '文件已删除或按存储规则清理', 423: '文件正在检测、复核或已被限制访问', 429: '操作过于频繁，请稍后重试' } as Record<number, string>)[status] || '文件详情加载失败，请稍后重试' }
export async function checkContent(id: string, preview = false, signal?: AbortSignal): Promise<void> {
  let response: Response
  const token = getToken()
  try { response = await fetch(`/${preview ? 'v' : 'd'}/${encodeURIComponent(id)}`, { method: 'HEAD', credentials: 'same-origin', cache: 'no-store', redirect: 'manual', signal: requestSignal(signal), headers: token ? { Authorization: `Bearer ${token}` } : {} }) }
  catch (failure) { if (failure instanceof DOMException && failure.name === 'AbortError') throw failure; throw new PortalError('无法连接下载服务，请重试') }
  // Remote/R2 objects are deliberately handed off with a cross-origin 307.
  // Browsers expose a manual cross-origin redirect as `opaqueredirect`; reaching
  // that response proves the RustPan access gate succeeded without making the
  // preflight depend on a second CDN/R2 request. The actual media/download then
  // follows its normal signed URL and can report a precise load failure itself.
  if (response.type === 'opaqueredirect' || (response.status >= 300 && response.status < 400)) return
  if (!response.ok) throw new PortalError(statusMessage(response.status), response.status)
}
export const getPublicStreamUrl = (id: string, purpose: 'preview' | 'download', signal?: AbortSignal) => request<{ url: string; expiresIn: number }>(`files/${encodeURIComponent(id)}/stream-token`, { purpose }, signal)
export function sizeText(bytes?: number): string { if (bytes === undefined || !Number.isFinite(Number(bytes))) return '—'; const value = Math.max(0, Number(bytes)); if (!value) return '0 B'; const i = Math.min(Math.floor(Math.log(value) / Math.log(1024)), 4); return `${(value / 1024 ** i).toFixed(i ? 1 : 0)} ${['B', 'KB', 'MB', 'GB', 'TB'][i]}` }
export const dateText = (value?: string) => formatPanTime(value, false)
export function safeUrl(value?: string | null): string { if (!value) return ''; if (value.startsWith('/') && !value.startsWith('//') && !value.includes('\\')) return value; try { const url = new URL(value); if (url.username || url.password) return ''; if (typeof location !== 'undefined' && url.origin === location.origin) return `${url.pathname}${url.search}${url.hash}`; return url.protocol === 'https:' ? url.href : '' } catch { return '' } }

export async function getPublicText(id: string, expectedSize: number, signal?: AbortSignal, profile?: PreviewProfile | null): Promise<{ text: string; truncated: boolean }> {
  const limit = 256 * 1024
  const token = getToken()
  const response = await fetch(`/v/${encodeURIComponent(id)}`, { headers: { Range: `bytes=0-${limit - 1}`, ...(token ? { Authorization: `Bearer ${token}` } : {}) }, credentials: 'same-origin', cache: 'no-store', signal: requestSignal(signal) }).catch((failure) => { if (failure instanceof DOMException && failure.name === 'AbortError') throw failure; throw new PortalError('文本预览连接失败，请重试') })
  if (!response.ok) throw new PortalError(statusMessage(response.status), response.status)
  const declared = Number(response.headers.get('content-length'))
  if (response.status !== 206 && (expectedSize > limit || declared > limit)) { await response.body?.cancel(); throw new PortalError('此文件暂不支持分段预览，请下载后打开') }
  const range = /^bytes 0-(\d+)\/(\d+|\*)$/.exec(response.headers.get('content-range') || '')
  if (response.status === 206 && (!range || Number(range[1]) >= limit || declared > limit)) { await response.body?.cancel(); throw new PortalError('文本预览响应不完整，请下载后打开') }
  const reader = response.body?.getReader(); if (!reader) throw new PortalError('无法读取文本内容')
  const chunks: Uint8Array[] = []; let length = 0, truncated = expectedSize > limit
  try { while (length < limit) { const part = await reader.read(); if (part.done) break; const take = part.value.subarray(0, limit - length); chunks.push(take); length += take.length; if (take.length < part.value.length || length >= limit) { truncated ||= take.length < part.value.length || expectedSize > limit; await reader.cancel(); break } } } finally { reader.releaseLock() }
  const bytes = new Uint8Array(length); let offset = 0; for (const chunk of chunks) { bytes.set(chunk, offset); offset += chunk.length }
  const decoded = inspectReviewText(bytes, truncated, profile)
  if (decoded.binary) throw new PortalError('已尝试适用的文本编码，仍未取得可读正文，暂不支持文本预览。')
  return decoded
}
