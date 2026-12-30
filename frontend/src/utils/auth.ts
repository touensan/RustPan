import Cookies from 'js-cookie'

const TokenKey = 'Admin-Token'
let uploadHandoff: string | undefined
let uploadHost = typeof document !== 'undefined' && typeof location !== 'undefined' && document.documentElement?.dataset?.uploadHost === location.hostname

// A URL fragment keeps the short upload handoff out of HTTP logs and referrers.
if (typeof location !== 'undefined' && (/^\/admin\/fast-upload\/?$/.test(location.pathname) || /^\/upload\/?$/.test(location.pathname))) {
  const params = new URLSearchParams(location.hash.slice(1))
  const handoff = params.get('upload-grant') || ''
  const theme = params.get('upload-theme')
  const acceptedTheme = theme === 'light' || theme === 'dark'
  const acceptedSession = /^rpu_[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+$/.test(handoff)
  if (acceptedTheme) localStorage.setItem('vueuse-color-scheme', theme)
  if (acceptedSession) {
    uploadHandoff = handoff
    uploadHost = true
  }
  if (uploadHost) Cookies.remove(TokenKey)
  if (params.has('upload-grant') || params.has('upload-session') || acceptedTheme) {
    history.replaceState(history.state, '', location.pathname + location.search)
  }
}

export function getToken(): string | undefined {
  return uploadHost ? undefined : Cookies.get(TokenKey)
}

export function takeUploadHandoff(): string | undefined {
  const value = uploadHandoff
  uploadHandoff = undefined
  return value
}

export function setToken(token: string, expiresInSeconds?: number): string | undefined {
  return Cookies.set(TokenKey, token, {
    sameSite: 'lax',
    secure: location.protocol === 'https:',
    ...(expiresInSeconds ? { expires: Math.max(1, expiresInSeconds) / 86400 } : {})
  })
}

export function removeToken(): void {
  Cookies.remove(TokenKey)
}
