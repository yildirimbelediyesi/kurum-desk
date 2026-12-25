// Reading and naming the health data. Colours only repeat what the text says.
const MISSING_AFTER = 20 * 60 // the service reports every 5 minutes

export function computerState(pc, now = Date.now() / 1000) {
  if (pc.uyari > 0) return 'danger'
  if (now - pc.son_gorulme > MISSING_AFTER) return 'silent'
  // Ten strained minutes a day is what a person starts to notice.
  if (pc.zorlanan >= 10 || pc.disk >= 95 || defender(pc) === false) return 'warning'
  return 'good'
}

// null when the service has not reported yet
export function defender(pc) {
  try {
    const d = JSON.parse(pc.defender)
    return Boolean(d.calisiyor && d.gercek_zamanli)
  } catch { return null }
}

export function bytes(n, locale) {
  if (!Number.isFinite(n)) return '—'
  const units = ['B', 'KB', 'MB', 'GB', 'TB']
  let i = 0
  while (n >= 1024 && i < units.length - 1) { n /= 1024; i++ }
  return n.toLocaleString(locale, { maximumFractionDigits:i > 2 ? 1 : 0 }) + ' ' + units[i]
}

export function percent(n, locale, digits = 0) {
  return Number.isFinite(n) ? (n / 100).toLocaleString(locale, { style:'percent', maximumFractionDigits:digits }) : '—'
}

// What an event says beyond its type, in the viewer's language.
export function eventNote(e, t) {
  let d = {}
  try { d = JSON.parse(e.ayrinti || '{}') } catch { /* free text is not shown */ }
  if (e.tur === 'yayilma') return t('health.spreadNote', { n:d.ic_adres ?? '?' })
  if (e.tur === 'supheli_baslatma') return t('health.startedBy', { name:e.ust_program || '?' })
  if (e.tur === 'defender_tespit') return d.ad || ''
  if (e.tur === 'defender_durum') return t(d.calisiyor && d.gercek_zamanli ? 'health.defenderOn' : 'health.defenderOff')
  if (/_(eklendi|kalkti)$/.test(e.tur)) return d.ad || ''
  return ''
}
