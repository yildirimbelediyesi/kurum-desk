import { createI18n } from 'vue-i18n'
import zhCN from './zh-CN.js'
import enUS from './en-US.js'
import trTR from './tr-TR.js'

import { zh, en } from './operations.js'
import * as management from './management.js'
import * as adminAccounts from './adminAccounts.js'
import * as delivery from './delivery.js'
import * as health from './health.js'

const messages = {
  'tr-TR': { ...trTR, health:health.tr },
  'zh-CN': { ...zhCN, ops:zh, management:management.zh, adminAccounts:adminAccounts.zh, delivery:delivery.zh, health:health.zh },
  'en-US': { ...enUS, ops:en, management:management.en, adminAccounts:adminAccounts.en, delivery:delivery.en, health:health.en },
}

function getDefaultLocale() {
  const stored = localStorage.getItem('quickdesk_admin_locale')
  if (stored && Object.hasOwn(messages, stored)) return stored
  return 'tr-TR'
}

const i18n = createI18n({
  legacy: false,
  locale: getDefaultLocale(),
  fallbackLocale: 'en-US',
  messages
})

export function setLocale(locale) {
  i18n.global.locale.value = locale
  localStorage.setItem('quickdesk_admin_locale', locale)
}

export function getLocale() {
  return i18n.global.locale.value
}

export default i18n
