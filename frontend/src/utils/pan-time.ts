const HAS_ZONE = /(?:Z|[+-]\d{2}:?\d{2})$/i

/** API DATETIME values without an offset are UTC, never browser-local time. */
export function panUtcDate(value?: string | null): Date | null {
  if (!value) return null
  const normalized = HAS_ZONE.test(value) ? value : value.replace(' ', 'T') + 'Z'
  const date = new Date(normalized)
  return Number.isNaN(date.getTime()) ? null : date
}

export function formatPanTime(value?: string | null, seconds = true): string {
  const date = panUtcDate(value)
  if (!date) return '—'
  const parts = new Intl.DateTimeFormat('en-CA', {
    timeZone: 'Asia/Shanghai',
    year: 'numeric',
    month: '2-digit',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
    ...(seconds ? { second: '2-digit' } : {}),
    hourCycle: 'h23',
  })
    .formatToParts(date)
    .reduce<Record<string, string>>((result, part) => {
      if (part.type !== 'literal') result[part.type] = part.value
      return result
    }, {})
  return `${parts.year}-${parts.month}-${parts.day} ${parts.hour}:${parts.minute}${seconds ? `:${parts.second}` : ''}`
}

/** A language-neutral timezone label that can be laid out independently. */
export const panTimeZone = 'UTC+8'
