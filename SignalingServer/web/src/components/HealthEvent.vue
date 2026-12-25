<template>
  <div class="health-event">
    <span :class="['badge', event.onem === 2 ? 'danger' : event.onem === 1 ? 'warning' : 'info']">{{ t(event.onem === 2 ? 'health.danger' : event.onem === 1 ? 'health.warning' : 'health.info') }}</span>
    <div class="what">
      <strong>{{ t('health.types.' + event.tur) }}<template v-if="event.program"> · {{ event.program }}</template></strong>
      <span v-if="reason">{{ reason }}</span>
      <span v-if="event.yol" class="path">{{ event.yol }}</span>
      <span v-if="event.imzalayan" class="dim">{{ t('health.signer') }}: {{ event.imzalayan }}</span>
      <slot />
    </div>
    <time class="dim">{{ formatTime(event.zaman * 1000, locale) }}</time>
  </div>
</template>

<script setup>
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { formatTime } from '../utils/deviceStatus.js'
import { eventNote } from '../utils/health.js'

const props = defineProps({ event:{ type:Object, required:true } })
const { t, locale } = useI18n()
const reason = computed(() => {
  const e = props.event
  const folder = /^(baslangic|gorev|hizmet)_eklendi$/.test(e.tur) && e.onem ? t(e.onem === 2 ? 'health.oddFolder' : 'health.userFolder') : ''
  return [folder, eventNote(e, t)].filter(Boolean).join(' · ')
})
</script>

<style scoped>
.health-event { display:grid; grid-template-columns:128px minmax(0,1fr) auto; gap:14px; padding:12px 0; align-items:start }
.health-event + .health-event { border-top:1px solid var(--line) }
.what { display:grid; gap:2px; font-size:13px; overflow-wrap:anywhere }
.what strong { font-size:14px; font-weight:600 }
.path { font-family:Consolas, monospace; font-size:12px; color:#51637c }
time { font-size:13px; white-space:nowrap }
.badge { justify-self:start; border-radius:5px; padding:2px 8px; font-size:12px; font-weight:500; background:#eef2f7; color:#51637c }
.badge.danger { background:#fdebec; color:#a92732 }
.badge.warning { background:#fff2dc; color:#8a4a05 }
@media(max-width:660px) { .health-event { grid-template-columns:minmax(0,1fr); gap:6px } }
</style>
