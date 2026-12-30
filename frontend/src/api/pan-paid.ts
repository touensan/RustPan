import { getToken } from '@/utils/auth'
export type PaidKind = 'file' | 'share'
export interface PaidQuote { kind: PaidKind; ref: string; name: string; priceCents: number; purchased: boolean; payTypes: string[]; owner: boolean; resourceUrl: string; loginRequiredForWallet: boolean; sellingEnabled: boolean }
export interface PaidOrder { orderId: string; kind: PaidKind; ref: string; name: string; amountCents: number; payType: string; status: 'pending' | 'fulfilled'; gatewayStatus: string; payInfo: string; resourceUrl: string; createdAt: string; fulfilledAt?: string; lastError: string; grantActive: boolean }
export class PaidError extends Error { constructor(message: string, public status = 0) { super(message) } }
export async function paidRequest<T = any>(path: string, method = 'GET', body?: unknown, params?: Record<string, string | number>): Promise<T> {
  const query = params ? '?' + new URLSearchParams(Object.entries(params).map(([k, v]) => [k, String(v)])) : '', token = getToken()
  const response = await fetch(`${import.meta.env.VITE_APP_BASE_API || '/api'}/pan/${path}${query}`, { method, credentials: 'same-origin', signal: AbortSignal.timeout(60000), headers: { 'Content-Type': 'application/json', ...(token ? { Authorization: `Bearer ${token}` } : {}) }, ...(body === undefined ? {} : { body: JSON.stringify(body) }) }).catch(() => { throw new PaidError('连接失败或请求超时，请核对原订单后重试') })
  const result = await response.json().catch(() => null)
  if (!response.ok || result?.code !== 200) throw new PaidError(result?.msg || '交易服务暂不可用，请稍后重试', response.status)
  return result
}
export const getPaidQuote = async (kind: PaidKind, ref: string): Promise<PaidQuote> => (await paidRequest('pay/quote', 'GET', undefined, { kind, ref })).data
export const createPaidOrder = async (body: { kind: PaidKind; ref: string; payType: string; requestKey: string; referralCode?: string; maxAmountCents: number }): Promise<PaidOrder> => (await paidRequest('pay/orders', 'POST', body)).data
export const getPaidOrder = async (id: string): Promise<PaidOrder> => (await paidRequest(`pay/orders/${encodeURIComponent(id)}`)).data
export const queryPaidOrder = async (id: string): Promise<PaidOrder> => (await paidRequest(`pay/orders/${encodeURIComponent(id)}/query`, 'POST', {})).data
export const paidMoney = (value: number) => `¥${(Number(value || 0) / 100).toFixed(2)}`
export const paidMethod = (value: string) => ({ wallet: '账户余额', alipay: '支付宝', wxpay: '微信支付', qqpay: 'QQ 支付' } as Record<string, string>)[value] || value
export function paymentUrl(value?: string): string { try { const url = new URL(value || ''); return url.protocol === 'https:' && !url.username && !url.password ? url.href : '' } catch { return '' } }
export function resourceUrl(value?: string): string { return value && /^\/(?:f|s)\/[a-f0-9]{32,64}$/.test(value) ? value : '' }
export interface PaidConfig { enabled: boolean; platformBps: number; referralBps: number; minPriceCents: number; maxPriceCents: number }
export interface PaidEarning { orderId: string; beneficiary: 'owner' | 'referrer' | 'platform'; userId: number; amountCents: number; resourceKind: PaidKind; resourceRef: string; name: string; createdAt: string }
export interface PaidGrant { orderId: string; buyerUserId: number | null; ownerUserId: number; resourceKind: PaidKind; resourceRef: string; resourceVersion: number; status: 'active' | 'revoked'; revokedBy?: number; revokeReason?: string; createdAt: string }
export interface ReferralInfo { code: string; url: string; referrerUserId: number | null; invitedCount: number }
export interface EarningsSummary { ownerCents: number; referralCents: number; platformCents: number; totalCents: number }
export type PaidList<T> = { code: number; rows: T[]; total: number; summary?: EarningsSummary }
export const getPaidConfig = async (management = false): Promise<PaidConfig> => (await paidRequest(`${management ? 'manage/' : ''}paid/config`)).data
export const savePaidConfig = (body: PaidConfig) => paidRequest('manage/paid/config', 'PUT', body)
export const getPaidOrders = (pageNum: number, pageSize: number, management = false) => paidRequest<PaidList<PaidOrder & { buyerUserId?: number; ownerUserId?: number }>>(`${management ? 'manage/' : ''}paid/orders`, 'GET', undefined, { pageNum, pageSize })
export const getPaidEarnings = (pageNum: number, pageSize: number, management = false) => paidRequest<PaidList<PaidEarning>>(`${management ? 'manage/' : ''}paid/earnings`, 'GET', undefined, { pageNum, pageSize })
export const getReferral = async (): Promise<ReferralInfo> => (await paidRequest('paid/referral')).data
export const bindReferral = async (code: string): Promise<ReferralInfo> => (await paidRequest('paid/referral', 'POST', { code })).data
export const savePaidPrices = async (kind: PaidKind, refs: string[], priceCents: number): Promise<{ succeeded: string[]; failed: { ref: string; message: string }[] }> => (await paidRequest('paid/prices', 'PUT', { kind, refs, priceCents })).data
export const getPaidGrants = (pageNum: number, pageSize: number) => paidRequest<PaidList<PaidGrant>>('manage/paid/grants', 'GET', undefined, { pageNum, pageSize })
export const managePaidOrder = (id: string, action: 'query' | 'replay') => paidRequest(`manage/paid/orders/${encodeURIComponent(id)}/${action}`, 'POST', {})
export const revokePaidGrant = (orderId: string, reason: string) => paidRequest('manage/paid/grants/revoke', 'POST', { orderId, reason })

export function captureReferral() { try { const query = new URLSearchParams(location.search), code = query.get('ref'); if (code && /^[a-f0-9]{32}$/.test(code)) { sessionStorage.setItem('rustpan.referral', code); query.delete('ref'); const rest = query.toString(); history.replaceState(history.state, '', location.pathname + (rest ? '?' + rest : '') + location.hash) } } catch { /* A visitor can still enter a referral code manually. */ } }
export function referralHint(): string { try { const code = sessionStorage.getItem('rustpan.referral') || ''; return /^[a-f0-9]{32}$/.test(code) ? code : '' } catch { return '' } }
