import { createRouter, createWebHashHistory } from 'vue-router'
import { canOpen } from '../utils/access.js'
import { hasSSOReply } from '../api/sso.js'
const LoginPage = () => import('../views/LoginPage.vue')
const HomePage = () => import('../views/HomePage.vue')
const PresetPage = () => import('../views/PresetPage.vue')
const DeviceListPage = () => import('../views/DeviceListPage.vue')
const DeviceDetailPage = () => import('../views/DeviceDetailPage.vue')
const HealthPage = () => import('../views/HealthPage.vue')
const HealthDetailPage = () => import('../views/HealthDetailPage.vue')
const UsersPage = () => import('../views/UsersPage.vue')
const UserDetailPage = () => import('../views/UserDetailPage.vue')
const AdminUserPage = () => import('../views/AdminUserPage.vue')
const DeviceGroupPage = () => import('../views/DeviceGroupPage.vue')
const AuditLogPage = () => import('../views/AuditLogPage.vue')
const SystemLogsPage = () => import('../views/SystemLogsPage.vue')
const WebhooksPage = () => import('../views/WebhooksPage.vue')
const SettingsPage = () => import('../views/SettingsPage.vue')

const routes = [
  { path: '/login', name: 'Login', component: LoginPage, meta: { public: true } },
  { path: '/', redirect: '/home' },
  { path: '/home', name: 'Home', component: HomePage, meta: { title: 'nav.dashboard' } },
  { path: '/preset', name: 'Preset', component: PresetPage, meta: { title: 'nav.preset' } },
  { path: '/devices', name: 'Devices', component: DeviceListPage, meta: { title: 'nav.devices' } },
  { path: '/devices/:deviceId', name: 'DeviceDetail', component: DeviceDetailPage, meta: { title: 'nav.devices' } },
  { path: '/health', name: 'Health', component: HealthPage, meta: { title: 'nav.health' } },
  { path: '/health/:id', name: 'HealthDetail', component: HealthDetailPage, meta: { title: 'nav.health' } },
  { path: '/users', name: 'Users', component: UsersPage, meta: { title: 'nav.users' } },
  { path: '/users/:id', name: 'UserDetail', component: UserDetailPage, meta: { title: 'nav.users' } },
  { path: '/admin-users', name: 'AdminUsers', component: AdminUserPage, meta: { title: 'nav.adminUsers' } },
  { path: '/device-groups', name: 'DeviceGroups', component: DeviceGroupPage, meta: { title: 'nav.deviceGroups' } },
  { path: '/audit-logs', name: 'AuditLogs', component: AuditLogPage, meta: { title: 'nav.auditLogs' } },
  { path: '/system-logs', name: 'SystemLogs', component: SystemLogsPage, meta: { title: 'nav.systemLogs' } },
  { path: '/webhooks', name: 'Webhooks', component: WebhooksPage, meta: { title: 'nav.webhooks' } },
  { path: '/settings', name: 'Settings', component: SettingsPage, meta: { title: 'nav.settings' } }
]

const router = createRouter({
  history: createWebHashHistory(),
  routes
})

router.beforeEach((to) => {
  if (to.meta.public) return
  if (hasSSOReply()) return '/login' // the sign-in page completes it
  const token = localStorage.getItem('quickdesk_admin_access_token')
  if (!token) {
    return '/login'
  }
  if (!canOpen(to.path)) return '/home'
})

export default router
