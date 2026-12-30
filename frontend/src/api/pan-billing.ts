import axios from 'axios'
import { getToken } from '@/utils/auth'
import { PanApiError } from './pan'
export interface BillingPlan { planId: number; name: string; description: string; groupId: number; groupName?: string; priceCents: number; periodUnit: string; periodCount: number; stackable: number | boolean; isPaid: number | boolean; uploadSize: number; storageBytes: number; enabled: number | boolean; sortOrder: number; allowUpload?: number | boolean; allowDelete?: number | boolean; allowPreview?: number | boolean; allowApi?: number | boolean; maxFileBytes?: number; maxStorageBytes?: number; maxActiveUploads?: number; storagePool?: string; overageCentsPerGib?: number }
export interface BillingGroup { groupId: number; name: string; enabled: number | boolean; allowUpload: number | boolean; allowDelete: number | boolean; allowPreview: number | boolean; allowApi: number | boolean; maxFileBytes: number; maxStorageBytes: number; maxActiveUploads: number; storagePool: string; overageCentsPerGib: number }
export interface BillingOrder { orderId: string; userId: number; kind: string; amountCents: number; cycles: number; payType: string; status: string; gatewayStatus?: string; payInfo?: string; lastError: string; createdAt: string; fulfilledAt?: string; snapshot?: BillingPlan & { storageGib?: number; months?: number } }
export interface Ledger { ledgerId: number; userId: number; deltaCents: number; balanceAfter: number; kind: string; sourceRef: string; note: string; createdAt: string }
export interface Member { userId: number; planId: number; planName: string; groupId: number; status: string; effectiveStatus: string; expiresAt: string | null; paid: number; addonStorageBytes?: number }
export interface ExtensionQuote { name: string; storageGib: number; months: number; stepGib: number; stepMonthCents: number; remainingBillingMonths: number; currentStorageBytes: number; addedStorageBytes: number; newStorageBytes: number; currentExpiresAt: string; newExpiresAt: string; storageCents: number; durationCents: number; totalCents: number }
export interface RedeemCode { codeId: number; codeHint: string; kind: 'recharge' | 'plan' | 'bundle'; amountCents: number; planId: number | null; cycles: number; maxUses: number; usedCount: number; perUserLimit: number; enabled: number; startsAt: string | null; expiresAt: string | null }
export interface RenewalReminder { stage: 'seven_days' | 'three_days' | 'expired' | 'moving'; level: 'warning' | 'error'; title: string; message: string; expiresAt: string; daysRemaining: number }
export interface BillingSummary { effective: BillingGroup & { paid: boolean }; balanceCents: number; membership: Member | null; renewalReminder: RenewalReminder | null; payTypes: string[] }
export interface Reply<T> { code: number; data: T; rows: T[]; total: number }
export async function billing<T = unknown>(method: string, path: string, body?: unknown, management = false, params?: unknown): Promise<Reply<T>> {
  try {
    const response = await axios.request({ baseURL: import.meta.env.VITE_APP_BASE_API, url: `/pan/${management ? 'manage/' : ''}billing/${path}`, method, data: body, params, timeout: 60000, headers: { Authorization: `Bearer ${getToken() || ''}` } })
    if (response.data.code !== 200) throw new PanApiError(response.data.msg || '交易操作未完成', response.data.code)
    return response.data
  } catch (e) { if (e instanceof PanApiError) throw e; if (axios.isAxiosError(e)) throw new PanApiError(e.response?.data?.msg || '交易服务暂不可用，请核对原订单后重试', e.response?.status || 0); throw e }
}
export const requestKey = () => crypto.randomUUID().replaceAll('-', '')
export const money = (cents: number) => `¥${(Number(cents || 0) / 100).toFixed(2)}`
export const payLabel = (type: string) => ({ wallet: '账户余额', alipay: '支付宝', wxpay: '微信支付', qqpay: 'QQ支付', free: '免费领取', redeem: '兑换码', admin: '管理员授予' }[type] || type)
export const orderLabel = (type: string) => ({ pending: '待确认', fulfilled: '已完成' }[type] || type)
export const periodLabel = (plan: BillingPlan) => plan.periodUnit === 'permanent' ? '永久有效' : `${plan.periodCount} ${({ day: '天', month: '个月', year: '年' }[plan.periodUnit] || plan.periodUnit)}`
