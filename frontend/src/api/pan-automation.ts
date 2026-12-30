import axios from 'axios'
import { getToken } from '@/utils/auth'

export async function automationRequest<T = any>(method: string, url: string, data?: unknown, params?: unknown): Promise<T> {
  try {
    const response = await axios.request({ baseURL: import.meta.env.VITE_APP_BASE_API, method, url, data, params, timeout: 30000, headers: { Authorization: `Bearer ${getToken() || ''}` } })
    if (response.data.code !== 200) throw new Error(response.data.msg || '操作未完成')
    return response.data
  } catch (error) {
    if (axios.isAxiosError(error)) throw new Error(error.response?.data?.msg || '连接失败，请稍后重试')
    throw error
  }
}
export const messageOf = (error: unknown) => error instanceof Error ? error.message : '操作失败，请重试'
export function bytes(value: number) {
  if (!Number.isFinite(Number(value)) || Number(value) <= 0) return '0 B'
  const index = Math.min(4, Math.floor(Math.log(Number(value)) / Math.log(1024)))
  return `${(Number(value) / 1024 ** index).toFixed(index ? 1 : 0)} ${['B', 'KiB', 'MiB', 'GiB', 'TiB'][index]}`
}
