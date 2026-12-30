export const REVIEW_TEXT_PREVIEW_LIMIT = 128 * 1024

export interface ReviewTextPreview {
  text: string
  truncated: boolean
  binary: boolean
  encoding?: string
}

function utf16Encoding(bytes: Uint8Array): 'utf-16le' | 'utf-16be' | '' {
  if (bytes.length >= 2 && bytes[0] === 0xff && bytes[1] === 0xfe) return 'utf-16le'
  if (bytes.length >= 2 && bytes[0] === 0xfe && bytes[1] === 0xff) return 'utf-16be'
  return ''
}

export interface PreviewProfile { kind: string; encoding: string; status: 'detected' | 'ready' | 'unreadable'; source: string }

export function inspectReviewText(bytes: Uint8Array, truncated: boolean, profile?: PreviewProfile | null): ReviewTextPreview {
  const unavailable = { text: '', truncated, binary: true }
  if (profile?.status === 'unreadable') return unavailable
  if (!bytes.length) return { text: '', truncated, binary: false }
  let utf16 = utf16Encoding(bytes)
  if (!utf16) {
    const pairs = Math.floor(bytes.length / 2)
    let even = 0, odd = 0
    for (let i = 0; i + 1 < bytes.length; i += 2) { if (!bytes[i]) even++; if (!bytes[i + 1]) odd++ }
    if (pairs > 1 && odd * 4 > pairs && even * 20 < pairs) utf16 = 'utf-16le'
    else if (pairs > 1 && even * 4 > pairs && odd * 20 < pairs) utf16 = 'utf-16be'
  }
  if (!utf16 && bytes.some(value => value < 0x20 && value !== 9 && value !== 10 && value !== 13)) return unavailable
  const supported = ['utf-8', 'utf-16le', 'utf-16be', 'gb18030', 'big5', 'shift_jis', 'euc-kr', 'windows-1252']
  const preferred = profile?.encoding?.toLowerCase()
  if (preferred && !supported.includes(preferred)) return unavailable
  const encodings = preferred ? [preferred] : utf16 ? [utf16] : supported.filter(value => !value.startsWith('utf-16'))
  for (const encoding of encodings) {
    try {
      const text = new TextDecoder(encoding, { fatal: true }).decode(bytes, { stream: truncated })
      if (/[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f-\u009f\ufffd]/.test(text)) continue
      const characters = [...text]
      // Markdown table pipes, mathematical notation and emoji are valid text.
      const readable = characters.filter(c => /[\p{L}\p{N}\s\p{P}\p{S}]/u.test(c)).length
      if (readable * 100 < characters.length * 85) continue
      return { text, truncated, binary: false, encoding }
    } catch { /* Try the next strictly decoded candidate. */ }
  }
  return unavailable
}
