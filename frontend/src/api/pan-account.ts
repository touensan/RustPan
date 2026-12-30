import axios, { type AxiosRequestConfig } from 'axios'
import { getToken } from '@/utils/auth'
import { PanApiError } from './pan'

export interface AccountReply<T = unknown> { code: number; msg?: string; data: T; token?: string; expiresInSeconds?: number; rows?: T[]; total?: number; imgUrl?: string }
export interface PublicPanConfig {
  site: { title?: string; description?: string; logo?: string }
  contact: { contactEnabled?: boolean; contactTitle?: string; contactText?: string; contactEmail?: string; contactUrl?: string; termsText?: string; privacyText?: string }
  auth: { enabled: boolean; allowRegister: boolean; mode: 'hybrid' | 'email_only' | 'oauth_only'; qqEnabled: boolean; wxEnabled: boolean; forceBindEmail: boolean; passwordMinLength: number }
}
export interface AccountProfile { userId: number; userName: string; nickName: string; avatar: string; email: string; emailVerified: number; locale: string; oauthProviders: { provider: string }[]; emailBindingRequired: boolean }
export interface AuthSettings { enabled: boolean; allowRegister: boolean; mode: string; apiUrl: string; appId: string; appKey: string; qqEnabled: boolean; wxEnabled: boolean; forceBindEmail: boolean; rememberLoginDays: number }
export interface ContactSettings { contactEnabled: boolean; contactTitle: string; contactText: string; contactEmail: string; contactUrl: string; contactQrUrl: string; termsText: string; privacyText: string }
export interface MailTemplate { code: string; subject: string; body: string; enabled: number | boolean; updatedAt?: string }
export interface MailLog { mailId: number; userId: number; purpose: string; status: string; attempts: number; lastError: string; sentAt: string | null; createdAt: string }

async function accountRequest<T = unknown>(config: AxiosRequestConfig, publicRequest = false): Promise<AccountReply<T>> {
  try {
    const response = await axios.request<AccountReply<T>>({ baseURL: import.meta.env.VITE_APP_BASE_API, timeout: 30000, ...config, headers: { ...(!publicRequest ? { Authorization: `Bearer ${getToken() || ''}` } : {}), ...config.headers } })
    if (response.data.code !== 200) throw new PanApiError(response.data.msg || '操作未完成，请重试', response.data.code)
    return response.data
  } catch (cause) {
    if (cause instanceof PanApiError) throw cause
    if (axios.isAxiosError(cause)) throw new PanApiError(cause.response?.data?.msg || '服务暂不可用，请稍后重试', cause.response?.status || 0)
    throw cause
  }
}
export const getPublicPanConfig = async () => (await accountRequest<PublicPanConfig>({ url: '/pan/site/config', method: 'get' }, true)).data
export const sendPublicEmailCode = (data: { email: string; purpose: 'register' | 'reset'; uuid: string; code: string }) => accountRequest({ url: '/pan/auth/email-code', method: 'post', data }, true)
export const registerPanAccount = (data: { username: string; email: string; password: string; emailCode: string }) => accountRequest({ url: '/pan/auth/register', method: 'post', data }, true)
export const resetPanPassword = (data: { email: string; password: string; emailCode: string }) => accountRequest({ url: '/pan/auth/reset-password', method: 'post', data }, true)
export const startOAuth = async (provider: 'qq' | 'wx') => (await accountRequest<{ url: string }>({ url: '/pan/auth/oauth/start', method: 'post', data: { provider }, withCredentials: true }, true)).data
export const exchangeOAuth = (exchangeCode: string) => accountRequest({ url: '/pan/auth/oauth/exchange', method: 'post', data: { exchangeCode }, withCredentials: true }, true)
export const getAccountProfile = async () => (await accountRequest<AccountProfile>({ url: '/pan/account/profile', method: 'get' })).data
export const bindAccountOAuth = async (provider: 'qq' | 'wx') => (await accountRequest<{ url: string }>({ url: '/pan/account/oauth/start', method: 'post', data: { provider }, withCredentials: true })).data
export const unbindAccountOAuth = (provider: 'qq' | 'wx', currentPassword?: string) => accountRequest({ url: `/pan/account/oauth/${provider}`, method: 'delete', data: { currentPassword: currentPassword || '' } })
export const saveAccountProfile = (data: Pick<AccountProfile, 'nickName' | 'avatar' | 'locale'>) => accountRequest({ url: '/pan/account/profile', method: 'put', data })
export const changeAccountPassword = (data: { oldPassword: string; newPassword: string }) => accountRequest({ url: '/pan/account/password', method: 'post', data })
export const sendAccountEmailCode = (data: { purpose: 'change_old' | 'change_new'; email?: string }) => accountRequest({ url: '/pan/account/email-code', method: 'post', data })
export const changeAccountEmail = (data: { email: string; oldCode: string; newCode: string }) => accountRequest({ url: '/pan/account/email', method: 'post', data })
export const uploadAccountAvatar = async (file: File) => {
  const data = new FormData(); data.append('avatarfile', file)
  return (await accountRequest({ url: '/system/user/profile/avatar', method: 'post', data })).imgUrl || ''
}
export const getAuthSettings = async () => (await accountRequest<AuthSettings>({ url: '/pan/manage/auth-config', method: 'get' })).data
export const saveAuthSettings = (data: AuthSettings) => accountRequest({ url: '/pan/manage/auth-config', method: 'put', data })
export const getContactSettings = async () => (await accountRequest<ContactSettings>({ url: '/pan/manage/site-config', method: 'get' })).data
export const saveContactSettings = (data: ContactSettings) => accountRequest({ url: '/pan/manage/site-config', method: 'put', data })
export const getMailTemplates = async () => (await accountRequest<MailTemplate[]>({ url: '/pan/manage/mail/templates', method: 'get' })).data
export const saveMailTemplate = (template: MailTemplate) => accountRequest({ url: '/pan/manage/mail/templates', method: 'put', data: { templateCode: template.code, subject: template.subject, body: template.body, enabled: !!template.enabled } })
export const getMailLogs = (pageNum: number, pageSize: number) => accountRequest<MailLog>({ url: '/pan/manage/mail/logs', method: 'get', params: { pageNum, pageSize } })

export function validPassword(password: string): boolean { return [...password].length >= 12 && new TextEncoder().encode(password).length <= 72 }
export function safeAccountRedirect(value: unknown): string {
  return typeof value === 'string' && value.startsWith('/') && !value.startsWith('//') && !value.includes('\\') && !['/login', '/register', '/reset-password'].some(path => value.startsWith(path)) ? value : '/index'
}
