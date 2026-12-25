// What the signed-in role may open. The server enforces the same rules; this
// only keeps screens and buttons that would be refused out of sight.
import { getAdminInfo } from '../api/auth.js'

const TECHNICIAN_PAGES = ['home', 'devices', 'health']

export const isTechnician = () => getAdminInfo()?.role === 'technician'

export function canOpen(path, technician = isTechnician()) {
  return !technician || TECHNICIAN_PAGES.includes(path.split(/[/?]/)[1])
}

export function roleKey(role) {
  return 'adminUser.' + ({ super_admin:'roleSuperAdmin', technician:'roleTechnician' }[role] || 'roleAdmin')
}
