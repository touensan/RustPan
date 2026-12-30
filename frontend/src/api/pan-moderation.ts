import axios, { type AxiosRequestConfig } from 'axios'
import { getToken } from '@/utils/auth'
import { PanApiError, type PanFile, type SecuritySummary } from '@/api/pan'
import { formatPanTime } from '@/utils/pan-time'
import { inspectReviewText, REVIEW_TEXT_PREVIEW_LIMIT, type ReviewTextPreview } from '@/utils/review-text-preview'

export interface Page<T> { rows: T[]; total: number; pageNum: number; pageSize: number }
export interface Scan {
  scanId: number; fileId: string; status: string; source: string; provider: string
  riskScore: number | string; reason: string; description?: string | null; coverage?: string; limitations?: string
  evidenceJson: string; reviewerId: number | null; legacySource?: string | null; legacyFileId?: number | null
  legacyScanId?: number | null; importBatch?: string | null; createdAt: string; fileName?: string; md5?: string; sha256?: string | null
  evidenceTimeline?: { order: number; kind: string; summary: string }[]
}
export interface Appeal {
  appealId: number; fileId: string; userId: number; name: string | null; reason: string
  status: 'pending' | 'approved' | 'rejected'; reviewNote: string; reviewerId: number | null
  createdAt: string; reviewedAt: string | null; securitySummary?: SecuritySummary | null
}
export interface RuleInput { code: string; title: string; matchType: 'extension' | 'filename' | 'text'; matchValue: string; action: 'blocked' | 'manual_review'; enabled: boolean }
export interface ModerationRule extends Omit<RuleInput, 'enabled'> { ruleId: number; enabled: number | boolean }
export interface AiProvider {
  code: string; model: string; endpoint: string; apiKey: string; enabled: boolean
  transcriptionEnabled?: boolean; transcriptionEndpoint?: string; transcriptionModel?: string
  weight?: number; timeoutSeconds?: number; webSearch?: boolean; [key: string]: unknown
}
export interface AiConfig { enabled: boolean; providers: AiProvider[]; [key: string]: unknown }
export interface ProviderTest { testId: number; mode: 'single' | 'chain'; providerCode: string; protocol: string; status: 'success' | 'error'; latencyMs: number; decisionStatus: string; riskScore: number | null; description: string; errorCode: string; createdAt?: string }
export interface ModerationConfig { ai: AiConfig | null; providerTests: ProviderTest[]; clamavMaxBytes: number; maxVideoFrames: number; videoFrameIntervalSeconds: number; videoWidth: number; workerConcurrency: number; failureAction: string }
export interface Overview { files: { status: string; total: number }[]; queue: { status: string; total: number }[] }
export interface ListQuery { pageNum?: number; pageSize?: number; status?: string; fileId?: string; keyword?: string; scope?: 'all'; source?: string; riskMin?: number; riskMax?: number; dateFrom?: string; dateTo?: string; sort?: 'latest' | 'recent_downloads' | 'queue_next' | 'queue_last' }

async function request<T>(config: AxiosRequestConfig): Promise<T> {
  try {
    const result = await axios.request<{ code: number; msg?: string; data: T }>({
      baseURL: import.meta.env.VITE_APP_BASE_API, timeout: 30000, ...config,
      headers: { Authorization: `Bearer ${getToken() || ''}`, ...config.headers }
    })
    if (result.data.code !== 200) throw new PanApiError(result.data.msg || '操作未完成，请重试', result.data.code)
    return result.data.data
  } catch (error) {
    if (error instanceof PanApiError) throw error
    if (axios.isAxiosError(error)) throw new PanApiError(error.response?.data?.msg || '连接失败或请求超时，请重试', error.response?.status || 0)
    throw error
  }
}

export const getModerationOverview = () => request<Overview>({ url: '/pan/moderation/overview' })
export const getModerationFiles = (params: ListQuery) => request<Page<PanFile>>({ url: '/pan/moderation/files', params })
export const getScans = (params: ListQuery) => request<Page<Scan>>({ url: '/pan/moderation/scans', params })
export const getAppeals = (params: ListQuery) => request<Page<Appeal>>({ url: '/pan/moderation/appeals', params })
export const createAppeal = (fileId: string, reason: string) => request<{ appealId: number }>({ url: '/pan/moderation/appeals', method: 'post', data: { fileId, reason } })
export const reviewAppeal = (id: number, status: 'approved' | 'rejected', note: string, confirmHighRisk: boolean) => request<unknown>({ url: `/pan/moderation/appeals/${id}/review`, method: 'post', data: { status, note, confirmHighRisk } })
export type FileReviewAction = 'approve' | 'block' | 'manual_review' | 'rescan'
export const reviewFile = (id: string, action: FileReviewAction, reason: string, confirmHighRisk = false, expectedSecurityStatus?: string) => request<unknown>({ url: `/pan/moderation/files/${encodeURIComponent(id)}/review`, method: 'post', data: { action, reason, confirmHighRisk, expectedSecurityStatus } })
export const reviewFilesBatch = (fileIds: string[], action: FileReviewAction, reason: string, confirmHighRisk = false) => request<{ succeeded: { fileId: string; securityStatus: string }[]; failed: { fileId: string; status: number; message: string }[]; batchLimit: number }>({ url: '/pan/moderation/files/batch', method: 'post', data: { fileIds, action, reason, confirmHighRisk }, timeout: 120000 })
export const getModerationConfig = () => request<ModerationConfig>({ url: '/pan/moderation/config' })
export const testModerationProviders = (mode: 'single' | 'chain', providerCode?: string) => request<{ selectedProvider: string | null; attempts: ProviderTest[] }>({ url: '/pan/moderation/providers/test', method: 'post', data: { mode, providerCode }, timeout: 150000 })
export const saveAiConfig = (data: AiConfig) => request<unknown>({ url: '/pan/manage/integrations/ai', method: 'put', data })
export const getModerationRules = () => request<{ rows: ModerationRule[] }>({ url: '/pan/moderation/rules' })
export const saveModerationRule = (id: number | undefined, data: RuleInput) => request<unknown>({ url: `/pan/moderation/rules${id === undefined ? '' : `/${id}`}`, method: id === undefined ? 'post' : 'put', data })
export const deleteModerationRule = (id: number) => request<unknown>({ url: `/pan/moderation/rules/${id}`, method: 'delete' })

// The short-lived capability is not a substitute for the current administrator session.
// Restrict the returned URL before attaching a bearer credential; never render file HTML.
async function getReviewCapability(file: Pick<PanFile, 'fileId' | 'name'>) {
  const token = await request<{ url: string; previewProfile?: import('@/utils/review-text-preview').PreviewProfile }>({ url: `/pan/moderation/files/${encodeURIComponent(file.fileId)}/review-token`, method: 'post', data: {} })
  const signed = new URL(token.url, window.location.origin)
  if (signed.origin !== window.location.origin || signed.pathname !== `/api/pan/moderation/review/${file.fileId}`) throw new PanApiError('审查地址无效')
  return { url: signed.href, previewProfile: token.previewProfile }
}
export async function getReviewUrl(file: Pick<PanFile, 'fileId' | 'name'>) { return (await getReviewCapability(file)).url }

export async function getReviewText(file: Pick<PanFile, 'fileId' | 'name' | 'byteSize'>, signal?: AbortSignal): Promise<ReviewTextPreview> {
  const capability = await getReviewCapability(file)
  const signed = capability.url
  const timeout = AbortSignal.timeout(30000)
  const requestSignal = signal ? AbortSignal.any([signal, timeout]) : timeout
  const response = await fetch(signed, {
    headers: { Authorization: `Bearer ${getToken() || ''}`, Range: `bytes=0-${REVIEW_TEXT_PREVIEW_LIMIT - 1}` },
    credentials: 'same-origin', cache: 'no-store', redirect: 'error', signal: requestSignal
  }).catch((failure) => {
    if (failure instanceof DOMException && failure.name === 'AbortError') throw failure
    throw new PanApiError('文本预览连接失败，请重试')
  })
  if (!response.ok) {
    const error = await response.json().catch(() => null)
    throw new PanApiError(error?.msg || '审查授权已失效或文件暂不可用', response.status)
  }
  const declared = Number(response.headers.get('content-length'))
  const range = /^bytes 0-(\d+)\/(\d+|\*)$/.exec(response.headers.get('content-range') || '')
  if (response.status !== 206 || !range || !Number.isFinite(declared) || declared < 0 || Number(range[1]) >= REVIEW_TEXT_PREVIEW_LIMIT || declared !== Number(range[1]) + 1) {
    await response.body?.cancel()
    throw new PanApiError('文件服务未返回安全的分段预览，请下载审查副本')
  }
  const bytes = new Uint8Array(await response.arrayBuffer())
  if (bytes.byteLength !== declared || bytes.byteLength > REVIEW_TEXT_PREVIEW_LIMIT) throw new PanApiError('文本预览响应超过安全上限，请下载审查副本')
  return inspectReviewText(bytes, Number(file.byteSize) > bytes.byteLength, capability.previewProfile)
}

export async function getReviewBlob(file: Pick<PanFile, 'fileId' | 'name'>, signal?: AbortSignal) {
  const signed = new URL(await getReviewUrl(file))
  const apiBase = String(import.meta.env.VITE_APP_BASE_API || '/api').replace(/\/$/, '')
  const response = await fetch(`${apiBase}${signed.pathname.slice(4)}${signed.search}`, {
    headers: { Authorization: `Bearer ${getToken() || ''}` }, credentials: 'same-origin', redirect: 'error', signal
  })
  if (!response.ok) {
    const error = await response.json().catch(() => null)
    throw new PanApiError(error?.msg || '审查授权已失效或文件暂不可用', response.status)
  }
  return await response.blob()
}

export async function downloadReview(file: Pick<PanFile, 'fileId' | 'name'>, signal?: AbortSignal) {
  const url = URL.createObjectURL(await getReviewBlob(file, signal))
  const anchor = document.createElement('a')
  anchor.href = url; anchor.download = file.name || file.fileId
  document.body.appendChild(anchor); anchor.click(); anchor.remove()
  window.setTimeout(() => URL.revokeObjectURL(url), 60000)
}

export function appealStatus(status: string) {
  const labels: Record<string, { label: string; type: 'warning' | 'success' | 'danger' | 'info' }> = {
    pending: { label: '等待复核', type: 'warning' }, approved: { label: '申诉通过', type: 'success' }, rejected: { label: '申诉驳回', type: 'danger' }
  }
  return labels[status] || { label: status, type: 'info' as const }
}
export const displayTime = (value: string | null | undefined) => formatPanTime(value)
export const errorMessage = (error: unknown) => error instanceof Error ? error.message : '操作失败，请重试'
