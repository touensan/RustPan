import axios from 'axios'
import { getToken } from '@/utils/auth'
import { PanApiError } from './pan'

export interface StoragePool {
  poolKey: string; driver: 'local' | 's3' | 'quark'; name: string; enabled: boolean | number; paidOnly?: boolean | number; readOnly: boolean | number
  configRef: number | null; capacityBytes: number; cleanupEnabled: boolean | number; targetPercent: number; cleanupBatch: number; idleDays: number
  fallbackPool: string | null; publicBaseUrl?: string | null; archiveDownloads?: number; physicalBytes?: number; objectCount?: number; referenceCount?: number
}
export interface StorageObject { objectId: number; storagePool: string; sha256: string; byteSize: number; refCount: number; storageState: string; readOnly: number; verifiedAt: string | null; createdAt: string }
export interface StorageFile { fileId: string; name: string; userId: number | null; objectId: number; byteSize: number; deletedAt: string | null; createdAt: string; storagePool: string; refCount: number; storageState: string; readOnly: number }
export interface StorageMigration { sourcePool?: string; transferBytes?: number; transferPhase?: string; migrationId: number; objectId: number; targetPool: string; targetObjectId: number | null; status: string; attempts: number; sourceBytes: number; movedReferences: number; verifiedSha256: string | null; lastError: string; createdAt: string }
export interface CleanupLog { cleanupId: number; objectId: number | null; fileId: string | null; poolKey: string; action: string; byteSize: number; detail: string; createdAt: string }
export interface StorageInstance { legacyId: number; enabled: boolean; endpoint: string; region: string; bucket: string; accessKeyId: string; secretAccessKey: string; objectPrefix: string; publicUrl: string; readOnly?: boolean; publicExposure?: boolean; [key: string]: unknown }
export interface QuarkInstance { legacyId: number; enabled: boolean; endpoint: string; username: string; password: string; objectPrefix: string; readOnly: boolean }
export interface Assignment { userId: number; poolKey: string; expiresAt: string; source: string }
export interface PublicStorageOverview { poolKey: string; name: string; capacityBytes: number; usedBytes: number; activeCapacityBytes: number; inactiveCapacityBytes: number; activeUsedBytes: number; inactiveUsedBytes: number; cleanupEnabled: boolean; targetPercent: number; estimatedCleanupAt: string | null; recentDailyGrowthBytes: number; policy: string }
interface Reply<T> { code: number; msg?: string; data: T; rows: T[]; total: number }
async function call<T = unknown>(method: string, endpoint: string, data?: unknown, params?: unknown): Promise<Reply<T>> {
  try {
    const response = await axios.request<Reply<T>>({ baseURL: import.meta.env.VITE_APP_BASE_API, url: '/pan/manage/' + endpoint, method, data, params, timeout: 60000, headers: { Authorization: `Bearer ${getToken() || ''}` } })
    if (response.data.code !== 200) throw new PanApiError(response.data.msg || '操作未完成，请重试', response.data.code)
    return response.data
  } catch (error) {
    if (error instanceof PanApiError) throw error
    if (axios.isAxiosError(error)) throw new PanApiError(error.response?.data?.msg || '存储服务暂不可用，请稍后重试', error.response?.status || 0)
    throw error
  }
}
export const storagePools = async () => (await call<{ pools: StoragePool[]; cacheLimitBytes: number; migrationQueueLimit: number; publicStorage: PublicStorageOverview }>('get', 'storage/pools')).data
export const savePool = (pool: StoragePool) => call('put', 'storage/pools', pool)
export const storageHealth = (poolKey: string) => call('post', 'storage/health', { poolKey })
export const storageObjects = (poolKey: string, pageNum: number, pageSize: number) => call<StorageObject>('get', 'storage/objects', undefined, { poolKey, pageNum, pageSize })
export const storageFiles = (filters: { poolKey: string; query: string; userId: number | null; includeDeleted: boolean; pageNum: number; pageSize: number }) => call<StorageFile>('get', 'storage/files', undefined, filters)
export const storageMigrations = (pageNum: number, pageSize: number) => call<StorageMigration>('get', 'storage/migrations', undefined, { pageNum, pageSize })
export const migrateObjects = async (objectIds: number[], targetPool: string) => (await call<{ queued: { objectId: number; migrationId: number }[]; skipped: { objectId: number; reason: string }[] }>('post', 'storage/migrations', { objectIds, targetPool })).data
export const migrationPreflight = async (objectId: number, targetPool: string) => (await call<{ allowed: boolean; referenceCount: number; byteSize: number }>('post', 'storage/preflight', { objectId, targetPool })).data
export const retryMigration = (migrationId: number) => call('post', 'storage/migrations/retry', { migrationId })
export const startInactivePaidR2Campaign = async (targetPool: string) => (await call<{ eligibleObjects: number; eligibleBytes: number; pending: number; processing: number }>('post', 'storage/migrations/inactive-paid-r2-to-quark', { targetPool })).data
export const storageLogs = (pageNum: number, pageSize: number) => call<CleanupLog>('get', 'storage/cleanup-logs', undefined, { pageNum, pageSize })
export const storageGc = async () => (await call<{ removedObjects: number }>('post', 'storage/gc')).data
export const storageInstances = async () => (await call<{ r2: StorageInstance[]; quark?: QuarkInstance[] } | null>('get', 'integrations/storage')).data
export const saveStorageInstances = (data: { r2: StorageInstance[]; quark: QuarkInstance[] }) => call('put', 'integrations/storage', data)
export const storageAssignments = async () => (await call<Assignment[]>('get', 'storage/assignments')).data
export const saveStorageAssignment = (data: { userId: number; poolKey: string; days: number }) => call('put', 'storage/assignments', data)
