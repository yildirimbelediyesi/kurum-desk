// Keycloak sign-in for the console: authorization code + PKCE. The one-time
// code goes to our server, so Keycloak tokens never reach the browser.
const PENDING = 'quickdesk_admin_sso'

function randomText() {
  return encode(crypto.getRandomValues(new Uint8Array(32)))
}
function encode(bytes) {
  return btoa(String.fromCharCode(...bytes)).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '')
}
const redirectURI = () => location.origin + '/admin/'

export async function getSSO() {
  try {
    const res = await fetch('/v1/admin/auth/sso')
    const data = res.ok ? await res.json() : null
    return data?.enabled ? data.sso : null
  } catch { return null }
}

export async function startSSO(sso) {
  const verifier = randomText(), state = randomText()
  const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(verifier))
  sessionStorage.setItem(PENDING, JSON.stringify({ verifier, state }))
  const url = new URL(sso.authorization_endpoint)
  url.search = new URLSearchParams({
    client_id: sso.client_id, scope: sso.scope, response_type: 'code', redirect_uri: redirectURI(),
    state, code_challenge: encode(new Uint8Array(digest)), code_challenge_method: 'S256', prompt: 'login',
  })
  location.assign(url)
}

export function hasSSOReply() {
  const query = new URLSearchParams(location.search)
  return query.has('state') && (query.has('code') || query.has('error'))
}

/** Reads and clears the reply so that a reload or bookmark cannot reuse it. */
export function takeSSOReply() {
  if (!hasSSOReply()) return null
  const query = new URLSearchParams(location.search)
  history.replaceState(history.state, '', location.pathname + location.hash)
  let pending = null
  try { pending = JSON.parse(sessionStorage.getItem(PENDING)) } catch { /* treated as missing */ }
  sessionStorage.removeItem(PENDING)
  if (!pending || pending.state !== query.get('state')) return { error: 'expired' }
  if (query.has('error')) return { error: 'cancelled' }
  return { code: query.get('code'), code_verifier: pending.verifier, redirect_uri: redirectURI() }
}
