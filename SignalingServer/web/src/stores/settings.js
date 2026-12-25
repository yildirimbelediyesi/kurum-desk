import { ref } from 'vue'
import { MARKA_ADI } from '../marka.js'
import { defineStore } from 'pinia'
import { getSettings } from '../api/settings.js'

export const useSettingsStore = defineStore('settings', () => {
  const siteName = ref(MARKA_ADI)
  let revision = 0
  const siteEnabled = ref(true)
  const loading = ref(true)

  async function loadSettings() {
    const ticket = ++revision
    loading.value = true
    try {
      // §2.2: /v1/settings/public returns snake_case (site_name etc.).
      // The store keeps camelCase variable names because JS convention
      // is camelCase, only the wire field names changed.
      const data = await getSettings()
      if (revision !== ticket) return
      siteName.value = data.site_name || MARKA_ADI
      siteEnabled.value = data.site_enabled !== false
    } catch (e) {
      console.error('加载设置失败:', e)
    } finally {
      loading.value = false
    }
  }

  function updateSettings(data) {
    revision++
    if (data.site_name !== undefined) {
      siteName.value = data.site_name || MARKA_ADI
    }
    if (data.site_enabled !== undefined) {
      siteEnabled.value = data.site_enabled
    }
  }

  return {
    siteName,
    siteEnabled,
    loading,
    loadSettings,
    updateSettings
  }
})
