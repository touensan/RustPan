import { getToken } from '@/utils/auth'
export interface OperationsUser { userId: number; userName: string; nickName: string; avatar?: string; email: string; phonenumber?: string; status: '0' | '1'; createTime?: string; groupId: number; groupName: string; usedBytes: number; reservedBytes: number; balanceCents: number; apiActive: boolean }
export interface OperationsUserStorage { userId: number; effective: { groupId: number; name: string; maxFileBytes: number; maxStorageBytes: number; storagePool: string; paid: boolean }; membership: null | { planId: number; planName: string; status: string; effectiveStatus: string; startsAt: string; expiresAt: string | null; storageBytes: number; addonStorageBytes: number }; files: { storageClass: 'temporary' | 'longTerm'; fileCount: number; byteSize: number }[]; migrations: { status: string; total: number; byteSize: number }[] }
export interface OperationsAudit { auditId: number; actorId: number; actorName?: string; action: string; targetType: string; targetId: string; reason: string; createdAt: string; detailsJson?: string }
export interface Diagnostics { installed: boolean; initializationLocked: boolean; version: string; uptimeSeconds: number; database: { connected: boolean; poolSize: number; idleConnections: number; migrationsApplied: number }; directories: { name: string; exists: boolean; writable: boolean }[]; workers: { name: string; enabled: boolean; queued: number; processing: number }[]; modules: { name: string; enabled: boolean; detail: string; route: string }[] }
export interface ViewSession { token: string; expiresIn: number; userId: number; userName: string; readOnly: boolean }
export class OperationsError extends Error { constructor(message: string, public status: number = 0) { super(message) } }
export async function operationsRequest(path: string, method = 'GET', body?: unknown, params?: Record<string, string | number>) {
  const query = params ? '?' + new URLSearchParams(Object.entries(params).map(([k, v]) => [k, String(v)])) : ''
  const response = await fetch(`${import.meta.env.VITE_APP_BASE_API || '/api'}/pan/manage/operations/${path}${query}`, { method, headers: { Authorization: `Bearer ${getToken() || ''}`, 'Content-Type': 'application/json' }, credentials: 'same-origin', signal: AbortSignal.timeout(30000), ...(body === undefined ? {} : { body: JSON.stringify(body) }) }).catch(() => { throw new OperationsError('连接失败或请求超时，请重试') })
  const result = await response.json().catch(() => null)
  if (!response.ok || result?.code !== 200) throw new OperationsError(result?.msg || '操作失败，请重新加载', response.status)
  return result
}
export const getDiagnostics = async (): Promise<Diagnostics> => (await operationsRequest('diagnostics')).data
export const getOperationsUsers = (pageNum: number, pageSize: number, search: string) => operationsRequest('users', 'GET', undefined, { pageNum, pageSize, search })
export const getOperationsGroups = async (): Promise<{ groupId: number; groupName: string; enabled: boolean }[]> => (await operationsRequest('groups')).data.map((group: { groupId: number; name: string; enabled: number | boolean }) => ({ groupId: Number(group.groupId), groupName: group.name, enabled: !!group.enabled }))
export const getOperationsUserStorage = async (id: number): Promise<OperationsUserStorage> => (await operationsRequest(`users/${id}/storage`)).data
export const saveOperationsUser = (id: number, body: { userName: string; nickName: string; avatar: string; email: string; phonenumber: string; status: '0' | '1'; groupId: number }) => operationsRequest(`users/${id}`, 'PUT', body)
export const resetOperationsPassword = (id: number, password: string) => operationsRequest(`users/${id}/reset-password`, 'POST', { password })
export const adjustOperationsBalance = async (id: number, deltaCents: number) => (await operationsRequest(`users/${id}/adjust-balance`, 'POST', { deltaCents, requestKey: crypto.randomUUID().replaceAll('-', '') })).data as { userId: number; balanceCents: number }
export const revokeOperationsKey = (id: number) => operationsRequest(`users/${id}/revoke-api`, 'POST', {})
export const createViewSession = async (id: number): Promise<ViewSession> => (await operationsRequest(`users/${id}/impersonate`, 'POST', {})).data
export const getOperationsAudit = (pageNum: number, pageSize: number, search: string) => operationsRequest('audit', 'GET', undefined, { pageNum, pageSize, search })
export type ExportKind = 'files' | 'users' | 'orders' | 'shares' | 'audit'
export async function exportOperations(kind: ExportKind, pageNum = 1) {
  pageNum = Number.isSafeInteger(pageNum) && pageNum > 0 ? pageNum : 1
  const response = await fetch(`${import.meta.env.VITE_APP_BASE_API || '/api'}/pan/manage/operations/export/${kind}?pageNum=${Math.max(1, Math.floor(pageNum))}`, { method: 'POST', headers: { Authorization: `Bearer ${getToken() || ''}` }, signal: AbortSignal.timeout(60000) }).catch(() => { throw new OperationsError('导出连接失败，请重试') })
  if (!response.ok) { const error = await response.json().catch(() => null); throw new OperationsError(error?.msg || '无法导出当前数据', response.status) }
  const maxBytes = 20 * 1024 * 1024
  if (Number(response.headers.get('content-length')) > maxBytes) { await response.body?.cancel(); throw new OperationsError('导出内容超过浏览器处理上限，请缩小导出范围') }
  if (!response.headers.get('content-type')?.includes('text/csv')) { await response.body?.cancel(); throw new OperationsError('导出结果格式异常，请重试') }
  const reader = response.body?.getReader(); if (!reader) throw new OperationsError('无法读取导出结果')
  const chunks: Uint8Array[] = []; let size = 0
  try { while (true) { const part = await reader.read(); if (part.done) break; size += part.value.length; if (size > maxBytes) { await reader.cancel(); throw new OperationsError('导出内容超过浏览器处理上限，请缩小导出范围') } chunks.push(part.value) } } finally { reader.releaseLock() }
  const url = URL.createObjectURL(new Blob(chunks as BlobPart[], { type: 'text/csv;charset=utf-8' })), link = document.createElement('a'); link.href = url; link.download = `rustpan-${kind}-page${pageNum}-${new Date().toISOString().slice(0, 10)}.csv`; document.body.appendChild(link); link.click(); link.remove(); setTimeout(() => URL.revokeObjectURL(url), 1000)
  return { page: Number(response.headers.get('x-export-page')) || pageNum, hasMore: ['true', '1'].includes(response.headers.get('x-export-has-more') || '') }
}
