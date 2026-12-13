const STORAGE_KEY = 'optiondesk.session.token'

export function captureTokenFromUrl(): void {
  try {
    const url = new URL(window.location.href)
    const token = url.searchParams.get('desk_token') || url.searchParams.get('token')
    if (token) {
      sessionStorage.setItem(STORAGE_KEY, token)
      url.searchParams.delete('desk_token')
      url.searchParams.delete('token')
      window.history.replaceState({}, '', url.pathname + url.search + url.hash)
    }
  } catch {
    /* ignore */
  }
}

export function getSessionToken(): string | null {
  try {
    return sessionStorage.getItem(STORAGE_KEY)
  } catch {
    return null
  }
}

export function setSessionToken(token: string): void {
  try {
    sessionStorage.setItem(STORAGE_KEY, token)
  } catch {
    /* ignore */
  }
}

export function clearSessionToken(): void {
  try {
    sessionStorage.removeItem(STORAGE_KEY)
  } catch {
    /* ignore */
  }
}

/** Fetch a fresh token from the backend (needed after server restart). */
export async function refreshSessionToken(): Promise<string | null> {
  clearSessionToken()
  try {
    const res = await fetch('/api/session/bootstrap', { credentials: 'same-origin' })
    if (!res.ok) return null
    const body = (await res.json()) as { token?: string }
    if (body.token) {
      setSessionToken(body.token)
      return body.token
    }
  } catch {
    /* offline / blocked */
  }
  return null
}

export async function ensureSessionToken(): Promise<string | null> {
  const existing = getSessionToken()
  if (existing) return existing
  return refreshSessionToken()
}

export function authHeaders(extra?: HeadersInit): Headers {
  const h = new Headers(extra)
  const token = getSessionToken()
  if (token) h.set('x-optiondesk-session', token)
  return h
}

export function wsUrl(path = '/ws/market'): string {
  const proto = window.location.protocol === 'https:' ? 'wss' : 'ws'
  const token = getSessionToken()
  const q = token ? `?desk_token=${encodeURIComponent(token)}` : ''
  return `${proto}://${window.location.host}${path}${q}`
}
