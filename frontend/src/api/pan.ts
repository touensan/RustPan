import axios, { type AxiosRequestConfig } from 'axios'
import { getToken } from '@/utils/auth'
import { fastUploadGrant, fastUploadPartGrant, uploadBase } from '@/utils/pan-transfer'

export interface PanFile {
  passwordRequired?: boolean
  fileId: string
  name: string
  extension: string
  byteSize: number
  securityStatus: string
  visibility: string
  userId: number | null
  uploaderName?: string | null
  uploaderUserName?: string | null
  sha256: string | null
  md5: string
  deletedAt: string | null
  createdAt: string
  updatedAt: string
  securitySummary?: SecuritySummary | null
  queueAhead?: number | null
  etaSeconds?: number | null
  queue_ahead?: number | null
  eta_seconds?: number | null
  queueRank?: number | null
  uploadIp?: string | null
  uploadIpLocation?: string | null
  storageProfile?: StorageProfile | null
}

export interface StorageProfile {
  speedClass?: 'high_speed' | 'standard'

  poolKey: string
  temporary: boolean
  activityClass: 'active' | 'inactive' | 'long_term'
  deletionHint: string
  estimatedDeletionAt?: string | null
}

export interface SecurityQueue {
  status: string
  attempts?: number | null
  position?: number | null
  ahead?: number | null
  queueAhead?: number | null
  etaSeconds?: number | null
  estimatedStartSeconds?: number | null
  estimatedCompletionSeconds?: number | null
  averageProcessingSeconds?: number | null
  updatedAt?: string | null
  message?: string
  queue_ahead?: number | null
  eta_seconds?: number | null
}

export interface SecuritySummary {
  asyncModeration?: boolean
  reviewLimited?: boolean
  storageUnavailable?: boolean
  inspectionRejected?: boolean
  displayStatus?: string
  failure?: { code: string; label: string; reason: string; action: string; automaticRetry: boolean; attempts?: number | null; retryNotBefore?: string | null }
  issueKind?: 'system' | 'inspection' | 'content' | 'none'
  status: string
  description: string
  source: string
  riskScore: number | string | null
  decidedAt: string | null
  coverage: string
  limitations: string
  historical: boolean
  historicalRetentionWarning?: boolean
  hasRecord: boolean
  manualDecision: boolean
  provider?: string
  decisionScanId?: number | null
  /** Compatibility mirrors; current responses normally nest estimates under queue. */
  queueAhead?: number | null
  etaSeconds?: number | null
  queue_ahead?: number | null
  eta_seconds?: number | null
  latest?: { scanId: number | null; status?: string | null; source?: string | null; description?: string | null; riskScore?: number | string | null; createdAt?: string | null }
  queue?: SecurityQueue
}

export interface PanQuota {
  uploadDefaults?: { visibility: 'public'|'hidden'|'private'|null; passwordRequired: boolean }
  groupId: number
  groupName: string
  usedBytes: number
  reservedBytes: number
  storageBytes: number
  personalUsedBytes: number
  maxFileBytes: number
  unlimitedFileSize?: boolean
  storagePool?: string
  storageDriver?: string
  canUpload: boolean
  canDelete: boolean
  canPreview: boolean
  chunkBytes: number
  paidEntitlement: boolean
  sharedSpace: boolean
  temporarySpace: boolean
  canPurchaseOverage: boolean
  overageCentsPerGib: number
  balanceCents: number
}

export interface PanFileQuery {
  pageNum?: number
  pageSize?: number
  keyword?: string
  status?: string
  extension?: string
  scope?: 'all'
  userId?: number
  sort?: 'latest' | 'oldest' | 'size_desc' | 'size_asc' | 'active' | 'downloads' | 'recent_downloads' | 'queue_next' | 'queue_last'
}

export interface UploadSession {
  uploadId: string
  name: string
  size: number
  chunkBytes: number
  partCount: number
  partConcurrency?: number
  receivedBytes: number
  status: string
  fileId: string | null
  expiresAt: string
  maxOverageCents?: number
  targetVisibility?: 'public' | 'hidden' | 'private'
  visibility?: 'public' | 'hidden' | 'private'
  passwordRequired?: boolean
  securityStatus?: string
  securitySummary?: SecuritySummary | null
  contentAllowed?: boolean
  referenceAllowed?: boolean
  /** Compatibility mirrors; current responses normally nest estimates under securitySummary.queue. */
  queueAhead?: number | null
  etaSeconds?: number | null
  detailUrl?: string
  downloadUrl?: string | null
  previewUrl?: string | null
  chargedCents?: number
  parts: { partIndex: number; byteSize: number; sha256: string }[]
}

/** Delivery returned by POST /pan/uploads/{id}/complete. */
export interface UploadDelivery {
  fileId: string
  name: string
  size: number
  sha256: string | null
  md5: string
  securityStatus: string
  securitySummary: SecuritySummary | null
  contentAllowed: boolean
  referenceAllowed: boolean
  visibility: 'public' | 'hidden' | 'private'
  passwordRequired: boolean
  detailUrl: string
  downloadUrl: string | null
  previewUrl: string | null
  chargedCents: number
  /** Compatibility mirrors for older deployments; current queue data is nested. */
  queueAhead?: number | null
  etaSeconds?: number | null
}

export interface PanBatchResult {
  succeeded: string[]
  failed: { fileId: string; message: string }[]
  batchLimit: number
}
export interface PanFileLink { fileId: string; visibility: 'public' | 'hidden' | 'private' | 'paused'; visibilityLocked: boolean; passwordRequired: boolean; url: string; priceCents: number }

export class PanApiError extends Error {
  constructor(message: string, public status = 0) { super(message) }
}

// Binary parts bypass the framework JSON duplicate-submit cache. Bearer values
// stay in headers; they are never included in download URLs or local upload state.
async function panRequest<T>(config: AxiosRequestConfig, baseURL = import.meta.env.VITE_APP_BASE_API || '/api'): Promise<T> {
  try {
    const response = await axios.request<{ code: number; msg?: string; data: T }>({
      baseURL,
      timeout: 30000,
      ...config,
      headers: { Authorization: `Bearer ${getToken() || ''}`, ...config.headers }
    })
    if (response.data.code !== 200) throw new PanApiError(response.data.msg || '操作未完成，请重试', response.data.code)
    return response.data.data
  } catch (error) {
    if (axios.isCancel(error)) throw error
    if (error instanceof PanApiError) throw error
    if (axios.isAxiosError(error)) {
      const status = error.response?.status || 0
      const fallback = error.code === 'ECONNABORTED' || status === 408 || status === 504 || status === 524
        ? '请求超时，请重试'
        : status ? `服务器返回错误（HTTP ${status}），请重试` : '连接失败，请检查网络后重试'
      throw new PanApiError(error.response?.data?.msg || fallback, status)
    }
    throw error
  }
}

const uploadHeaders = () => {
  const grant = fastUploadGrant()
  return grant ? { Authorization: `Bearer ${grant}` } : undefined
}
export const getPanQuota = () => panRequest<PanQuota>({ url: '/pan/quota', method: 'get', headers: uploadHeaders() })
export const getPanFiles = (params: PanFileQuery) => panRequest<{ rows: PanFile[]; total: number; pageNum: number; pageSize: number }>({ url: '/pan/files', method: 'get', params })
export const renamePanFile = (id: string, name: string) => panRequest<{ fileId: string }>({ url: `/pan/files/${encodeURIComponent(id)}`, method: 'patch', data: { name } })
export const getPanFileLink = (id: string) => panRequest<PanFileLink>({ url: `/pan/files/${encodeURIComponent(id)}/link`, method: 'get' })
export const saveFileAccess = (data: { fileIds?: string[]; visibility?: 'public'|'private'|'hidden'; codeAction: 'keep'|'set'|'clear'; extractionCode?: string }) =>
  panRequest({ url: data.fileIds ? '/pan/files/access-batch' : '/pan/upload-defaults', method: data.fileIds ? 'post' : 'put', data })
export const savePanFileLink = (id: string, data: { visibility: PanFileLink['visibility']; extractionCode?: string; clearCode?: boolean }) => panRequest<{ fileId: string; url: string }>({ url: `/pan/files/${encodeURIComponent(id)}/link`, method: 'put', data })
export const getPanStreamUrl = (id: string, purpose: 'preview' | 'download') => panRequest<{ url: string; expiresIn: number }>({ url: `/pan/files/${encodeURIComponent(id)}/stream-token`, method: 'post', data: { purpose } })
export const batchPanFiles = (action: 'trash' | 'restore' | 'purge' | 'emptyTrash', fileIds: string[]) => panRequest<PanBatchResult>({ url: '/pan/files/batch', method: 'post', data: { action, fileIds }, timeout: 120000 })
export const createPanUpload = (file: File, maxOverageCents = 0, delivery?: { visibility?: 'public' | 'hidden' | 'private'; extractionCode?: string }) => panRequest<UploadSession>({ url: '/pan/uploads', method: 'post', headers: uploadHeaders(), data: { name: file.name, size: file.size, maxOverageCents, visibility: delivery?.visibility, extractionCode: delivery?.extractionCode } })
export const getPanUpload = (id: string) => panRequest<UploadSession>({ url: `/pan/uploads/${encodeURIComponent(id)}`, method: 'get', headers: uploadHeaders() })
export const cancelPanUpload = (id: string) => panRequest<unknown>({ url: `/pan/uploads/${encodeURIComponent(id)}`, method: 'delete', headers: uploadHeaders() })
export const completePanUpload = (id: string, signal?: AbortSignal) => panRequest<UploadDelivery>({ url: `/pan/uploads/${encodeURIComponent(id)}/complete`, method: 'post', headers: uploadHeaders(), data: {}, timeout: 180000, signal })
export const revokePanUploadFile = (id: string) => panRequest<unknown>({ url: `/pan/uploads/${encodeURIComponent(id)}/revoke`, method: 'post', headers: uploadHeaders() })
export async function putPanPart(id: string, index: number, part: Blob, signal: AbortSignal, onProgress: (bytes: number) => void) {
  // Use the page's origin for normal parts. Preserve the configured upload
  // route for parts above Cloudflare's 100 MB minimum plan limit.
  const accelerated = part.size > 100_000_000 ? await uploadBase() : ''
  const authorized = accelerated ? { Authorization: `Bearer ${await fastUploadPartGrant(id)}` } : uploadHeaders()
  return panRequest<unknown>({
    url: `/pan/uploads/${encodeURIComponent(id)}/parts/${index}`, method: 'put', data: part,
    headers: { 'Content-Type': 'application/octet-stream', ...authorized }, timeout: 180000, signal,
    onUploadProgress: event => onProgress(event.loaded)
  }, accelerated ? `${accelerated}/api` : undefined)
}

export async function downloadPanFile(file: PanFile, signal?: AbortSignal) {
  const grant = await getPanStreamUrl(file.fileId, 'download')
  if (signal?.aborted) return
  const url = new URL(grant.url, location.origin)
  if (url.origin !== location.origin || !url.pathname.startsWith('/d/')) throw new PanApiError('下载地址无效，请联系站点管理员')
  const anchor = document.createElement('a')
  anchor.href = url.href
  anchor.download = file.name
  anchor.referrerPolicy = 'no-referrer'
  document.body.appendChild(anchor)
  anchor.click()
  anchor.remove()
}

export function formatFileSize(bytes: number | null | undefined): string {
  if (bytes === null || bytes === undefined || !Number.isFinite(Number(bytes))) return '—'
  const size = Math.max(0, Number(bytes))
  if (size === 0) return '0 B'
  const index = Math.min(Math.floor(Math.log(size) / Math.log(1024)), 4)
  return `${(size / 1024 ** index).toFixed(index === 0 ? 0 : 1)} ${['B', 'KB', 'MB', 'GB', 'TB'][index]}`
}

export function fileStatus(file: PanFile): { label: string; type: 'info' | 'warning' | 'success' | 'danger' } {
  if (file.deletedAt) return { label: '回收站', type: 'info' }
  if (['pending', 'processing'].includes(file.securityStatus) && file.securitySummary?.displayStatus) return { label: file.securitySummary.displayStatus, type: 'warning' }
  if (file.securityStatus === 'manual_review') {
    const summary = file.securitySummary
    const risk = Number(summary?.riskScore)
    if (summary?.source === 'ai' && Number.isFinite(risk) && risk >= 0.78) return { label: '可能有风险', type: 'warning' }
    if (summary?.source === 'legacy') return { label: '待复核', type: 'warning' }
    return { label: '待人工确认', type: 'warning' }
  }
  const statuses: Record<string, { label: string; type: 'info' | 'warning' | 'success' | 'danger' }> = {
    pending: { label: '待检测', type: 'warning' }, processing: { label: '检测中', type: 'warning' },
    blocked: { label: '已封禁', type: 'danger' },
    normal: { label: '检测通过', type: 'success' }, approved: { label: '人工通过', type: 'success' }
  }
  return statuses[file.securityStatus] || { label: '待确认', type: 'info' }
}

export const mayDownload = (file: PanFile) => !file.deletedAt && ['normal', 'approved'].includes(file.securityStatus)
