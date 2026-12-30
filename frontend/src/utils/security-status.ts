export function securityStatusInfo(status?: string): {
  label: string
  type: 'success' | 'warning' | 'danger' | 'info'
} {
  switch (status) {
    case 'normal':
      return { label: '检测通过', type: 'success' }
    case 'approved':
      return { label: '人工通过', type: 'success' }
    case 'blocked':
      return { label: '未通过', type: 'danger' }
    case 'processing':
      return { label: '检测中', type: 'info' }
    case 'pending':
      return { label: '待检测', type: 'info' }
    case 'manual_review':
      return { label: '可能有风险', type: 'warning' }
    default:
      return { label: '暂无结论', type: 'info' }
  }
}

export function durationText(seconds?: number | null): string {
  if (seconds === null || seconds === undefined) return ''
  const value = Number(seconds)
  if (!Number.isFinite(value) || value < 0) return ''
  const rounded = Math.ceil(value)
  if (rounded < 60) return `${Math.max(1, rounded)} 秒`
  const minutes = Math.floor(rounded / 60)
  const remainder = rounded % 60
  return remainder ? `${minutes} 分 ${remainder} 秒` : `${minutes} 分钟`
}

export function moderationQueueText(status?: string, queueAhead?: number | null, etaSeconds?: number | null): string {
  const aheadValue = queueAhead === null || queueAhead === undefined ? Number.NaN : Number(queueAhead)
  const ahead = Number.isFinite(aheadValue) && aheadValue >= 0 ? Math.floor(aheadValue) : null
  const eta = durationText(etaSeconds)
  if (status === 'processing') return eta ? `AI 正在检测，预计还需 ${eta}` : 'AI 正在检测，预计完成时间正在更新'
  if (!['pending', 'queued', 'retry_wait'].includes(status || '')) return ''
  const position = ahead === null ? '正在获取排队位置' : ahead === 0 ? '前面已无等待文件' : `前面还有 ${ahead} 个文件`
  return eta ? `${position}，预计 ${eta}后开始检测` : `${position}，预计等待时间正在更新`
}

export function isInputAdaptationMessage(value?: string | null): boolean {
  return /(超过.{0,12}(自动分析|模型|输入).{0,12}(上限|限制)|(图片|视频|音频|文件).{0,10}(太大|过大).{0,14}(分析|模型|输入)|(?:input|payload|image|video|audio).{0,24}(?:limit|too large|payload too large))/i.test(value || '')
}

export function moderationDescription(value?: string | null): string {
  if (isInputAdaptationMessage(value)) return '原始文件需先压缩或抽样后继续由 AI 分析；输入大小不是内容风险结论。'
  if (/该文件已通过旧站审核/.test(value || '')) return '检测未发现明确风险，下载或打开前请确认文件来源可靠。'
  if (/^(BYPAN历史审核状态|旧站审核记录|历史审核状态)$/i.test((value || '').trim())) {
    return '检测未发现明确风险，下载或打开前请确认文件来源可靠。'
  }
  return value?.replace(/旧站审核记录|BYPAN历史审核状态|历史审核状态/g, '安全检测').replace(/（历史记录）/g, '') || '尚未生成可靠的检测描述。'
}
