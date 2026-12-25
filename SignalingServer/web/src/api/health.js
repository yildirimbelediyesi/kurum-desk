// /v1/admin/monitoring/* — what the computer health service collected (KURUM).
import { authJson } from './auth.js'

const BASE = '/v1/admin/monitoring'

export const getComputers = () => authJson(`${BASE}/computers`)
export const getComputer = (id, hours) => authJson(`${BASE}/computers/${encodeURIComponent(id)}?hours=${hours}`)
export const getHealthEvents = days => authJson(`${BASE}/events?days=${days}`)
