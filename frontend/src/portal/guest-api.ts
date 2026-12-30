import { uploadBase } from '../utils/pan-transfer'
import axios from 'axios'
import { PortalError, request } from './api'
import type { SecuritySummary, UploadDelivery } from '@/api/pan'
export interface UploadPolicy { anonymousEnabled: boolean; maxFileBytes: number; chunkBytes: number; expiresInHours: number; requiresReview: boolean }
export interface GuestSession { uploadId: string; uploadToken?: string; name: string; size: number; chunkBytes: number; partCount: number; partConcurrency?: number; receivedBytes: number; status: string; fileId: string | null; expiresAt: string; targetVisibility?: 'public' | 'hidden' | 'private'; visibility?: 'public' | 'hidden' | 'private'; passwordRequired?: boolean; securityStatus?: string; securitySummary?: SecuritySummary | null; contentAllowed?: boolean; referenceAllowed?: boolean; /** Compatibility mirrors; current queue data is nested under securitySummary.queue. */ queueAhead?: number | null; etaSeconds?: number | null; detailUrl?: string; downloadUrl?: string | null; previewUrl?: string | null; chargedCents?: number; parts: { partIndex: number; byteSize: number; sha256: string }[] }
export type GuestDelivery = UploadDelivery
export const getGuestPolicy = () => request<UploadPolicy>('public/upload-policy')
async function guestRequest<T>(method: string, path: string, token?: string, body?: unknown, signal?: AbortSignal, progress?: (bytes: number) => void): Promise<T> {
  try {
    const response = await axios.request<{ code: number; msg?: string; data: T }>({ method, url: `${path.startsWith('uploads') ? await uploadBase() : ''}/api/pan/${path}`, data: body, signal, timeout: 180000, headers: { ...(token ? { 'x-pan-upload-token': token } : {}), ...(body instanceof Blob ? { 'Content-Type': 'application/octet-stream' } : {}) }, ...(progress ? { onUploadProgress: event => progress(event.loaded) } : {}) })
    if (response.data.code !== 200) throw new PortalError(response.data.msg || '上传失败，请重试', response.data.code)
    return response.data.data
  } catch (error) { if (axios.isCancel(error)) throw error; if (error instanceof PortalError) throw error; if (axios.isAxiosError(error)) throw new PortalError(error.response?.data?.msg || '上传连接中断，请重试', error.response?.status || 0); throw error }
}
export const newGuestSession = (file: File, delivery: { visibility: 'public' | 'hidden'; extractionCode?: string }) => guestRequest<GuestSession>('POST', 'uploads', undefined, { name: file.name, size: file.size, visibility: delivery.visibility, extractionCode: delivery.extractionCode || undefined })
export const getGuestSession = (id: string, token: string) => guestRequest<GuestSession>('GET', `uploads/${id}`, token)
export const cancelGuestSession = (id: string, token: string) => guestRequest('DELETE', `uploads/${id}`, token)
export const putGuestPart = (id: string, token: string, index: number, part: Blob, signal: AbortSignal, progress: (bytes: number) => void) => guestRequest('PUT', `uploads/${id}/parts/${index}`, token, part, signal, progress)
export const finishGuestSession = (id: string, token: string, signal: AbortSignal) => guestRequest<GuestDelivery>('POST', `uploads/${id}/complete`, token, {}, signal)
export const revokeGuestFile = (id: string, token: string) => guestRequest('DELETE', `anonymous/files/${id}`, token)
