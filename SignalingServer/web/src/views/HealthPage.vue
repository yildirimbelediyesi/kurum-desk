<template>
  <div class="ops-page health-page">
    <div class="page-header">
      <div>
        <h2>{{ t('nav.health') }}</h2>
        <p class="page-caption">{{ t('health.caption') }}</p>
      </div>
      <el-button type="primary" :icon="Refresh" :loading="loading" @click="load">{{ t('common.refresh') }}</el-button>
    </div>
    <el-result v-if="error" icon="warning" :title="error">
      <template #extra><el-button @click="load">{{ t('ops.retry') }}</el-button></template>
    </el-result>
    <template v-else>
      <section class="tiles">
        <div v-for="[key, value, bad] in tiles" :key="key" class="tile">
          <span>{{ t('health.' + key) }}</span>
          <b :class="{ negative:bad && value }">{{ ready ? value.toLocaleString(locale) : '—' }}</b>
          <small>{{ t('health.' + key + 'Note') }}</small>
        </div>
      </section>
      <section class="surface">
        <div class="tools">
          <el-radio-group v-model="tab" :aria-label="t('nav.health')">
            <el-radio-button value="computers">{{ t('health.tabComputers') }}</el-radio-button>
            <el-radio-button value="events">{{ t('health.tabEvents') }}</el-radio-button>
          </el-radio-group>
          <template v-if="tab === 'computers'">
            <el-checkbox v-model="attention">{{ t('health.attention') }}</el-checkbox>
            <el-input v-model="search" class="search" :placeholder="t('health.search')" :aria-label="t('health.search')" :prefix-icon="Search" clearable />
          </template>
          <el-select v-else v-model="days" class="days" :aria-label="t('health.range')" @change="load">
            <el-option v-for="d in [1, 7, 30]" :key="d" :value="d" :label="t('health.d' + d)" />
          </el-select>
        </div>
        <div v-loading="loading" class="body">
          <template v-if="tab === 'computers'">
            <el-table v-if="rows.length" :data="rows" row-key="cihaz" row-class-name="clickable-row" @row-click="open">
              <el-table-column :label="t('health.computer')" min-width="170" sortable :sort-by="['host_name']">
                <template #default="{ row }">
                  <router-link :to="'/health/' + row.cihaz" class="name" @click.stop>{{ row.host_name || row.cihaz.slice(0, 8) }}</router-link>
                  <div class="dim small">{{ row.isletim }}</div>
                </template>
              </el-table-column>
              <el-table-column :label="t('health.state')" min-width="140" sortable :sort-method="byState">
                <template #default="{ row }"><span :class="['state', computerState(row)]">{{ t('health.' + computerState(row)) }}</span></template>
              </el-table-column>
              <el-table-column prop="cpu" :label="t('health.cpu')" width="105" sortable align="right"><template #default="{ row }">{{ row.dakika ? percent(row.cpu, locale) : '—' }}</template></el-table-column>
              <el-table-column prop="ram" :label="t('health.ram')" width="100" sortable align="right"><template #default="{ row }">{{ row.dakika ? percent(row.ram, locale) : '—' }}</template></el-table-column>
              <el-table-column prop="disk" :label="t('health.disk')" width="140" sortable align="right"><template #default="{ row }"><span :class="{ negative:row.disk >= 95 }">{{ row.dakika ? percent(row.disk, locale) : '—' }}</span></template></el-table-column>
              <el-table-column prop="zorlanan" :label="t('health.strainedMin')" width="150" sortable align="right"><template #default="{ row }">{{ t('health.minutes', { n:row.zorlanan }) }}</template></el-table-column>
              <el-table-column prop="uyari" :label="t('health.security')" min-width="170" sortable>
                <template #default="{ row }">
                  <div :class="{ negative:row.uyari }">{{ row.uyari ? t('health.alarmCount', { n:row.uyari }) : t('health.clean') }}</div>
                  <div class="dim small">{{ [row.incele && t('health.reviewCount', { n:row.incele }), defender(row) === false && t('health.defenderOff')].filter(Boolean).join(' · ') }}</div>
                </template>
              </el-table-column>
              <el-table-column prop="son_gorulme" :label="t('health.lastData')" min-width="150" sortable><template #default="{ row }">{{ formatTime(row.son_gorulme * 1000, locale) }}</template></el-table-column>
            </el-table>
            <el-empty v-else-if="ready" :image-size="70" :description="computers.length ? t('health.noMatch') : t('health.empty')" />
          </template>
          <div v-else class="events">
            <HealthEvent v-for="e in events" :key="e.tur + e.program + e.yol" :event="e">
              <span class="hosts">{{ t('health.where') }}:
                <router-link v-for="[id, name] in e.ornek" :key="id" :to="'/health/' + id">{{ name || id.slice(0, 8) }}</router-link>
                <template v-if="e.bilgisayar > e.ornek.length">{{ t('health.more', { n:e.bilgisayar - e.ornek.length }) }}</template>
              </span>
            </HealthEvent>
            <el-empty v-if="ready && !events.length" :image-size="70" :description="t('health.noEvents')" />
          </div>
        </div>
      </section>
    </template>
  </div>
</template>

<script setup>
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import { Refresh, Search } from '@element-plus/icons-vue'
import { getComputers, getHealthEvents } from '../api/health.js'
import { computerState, defender, percent } from '../utils/health.js'
import { formatTime } from '../utils/deviceStatus.js'
import HealthEvent from '../components/HealthEvent.vue'

const { t, locale } = useI18n()
const router = useRouter()
const computers = ref([]), events = ref([])
const loading = ref(false), ready = ref(false), error = ref('')
const tab = ref('computers'), search = ref(''), attention = ref(false), days = ref(7)
const ORDER = ['danger', 'warning', 'silent', 'good']
const byState = (a, b) => ORDER.indexOf(computerState(a)) - ORDER.indexOf(computerState(b))
const rows = computed(() => {
  const q = search.value.trim().toLocaleLowerCase('tr')
  return computers.value.filter(c => (!q || c.host_name.toLocaleLowerCase('tr').includes(q)) && (!attention.value || computerState(c) !== 'good')).sort(byState)
})
const tiles = computed(() => {
  const all = computers.value
  return [
    ['total', all.length],
    ['reporting', all.filter(c => Date.now() / 1000 - c.son_gorulme <= 1200).length],
    ['strained', all.filter(c => c.zorlanan >= 10).length, true],
    ['alarms', all.filter(c => c.uyari > 0).length, true],
  ]
})
const open = row => router.push('/health/' + row.cihaz)
let alive = true, seq = 0
async function load() {
  const request = ++seq
  loading.value = true
  try {
    const [list, found] = await Promise.all([getComputers(), getHealthEvents(days.value)])
    if (!alive || request !== seq) return
    computers.value = list.items || []
    events.value = found.items || []
    error.value = ''
    ready.value = true
  } catch (e) {
    if (alive && request === seq) error.value = t(e.code === 'MONITORING_DISABLED' ? 'health.disabled' : 'health.failed')
  } finally {
    if (request === seq) loading.value = false
  }
}
onMounted(load)
onUnmounted(() => { alive = false })
</script>

<style scoped>
.tiles { display:grid; grid-template-columns:repeat(4,minmax(0,1fr)); gap:16px; margin-bottom:16px }
.tile { background:#fff; border:1px solid var(--line); border-radius:12px; padding:15px 20px; display:grid }
.tile span { font-weight:500; color:#445770 }
.tile b { font-size:28px; font-weight:650; line-height:1.4; font-variant-numeric:tabular-nums }
.tile small { color:var(--muted); font-size:13px }
.surface { background:#fff; border:1px solid var(--line); border-radius:12px; overflow:hidden }
.tools { display:flex; flex-wrap:wrap; gap:16px; align-items:center; padding:16px 18px }
.search { width:260px; margin-left:auto }
.days { width:150px; margin-left:auto }
.events { padding:0 18px 8px; min-height:80px }
.name { color:var(--accent); font-weight:600; text-decoration:none }
.small { font-size:12px }
.state { display:inline-flex; align-items:center; gap:7px; white-space:nowrap }
.state::before { content:""; width:8px; height:8px; border-radius:50%; background:#98a6ba }
.state.good { color:#0d6e53 }
.state.good::before { background:#14a377 }
.state.warning { color:#8a4a05 }
.state.warning::before { background:#e08a1e }
.state.danger { color:#a92732; font-weight:600 }
.state.danger::before { background:var(--el-color-danger) }
.hosts a { color:var(--accent); margin-right:8px }
:deep(.clickable-row) { cursor:pointer }
@media(max-width:1000px) { .tiles { grid-template-columns:repeat(2,minmax(0,1fr)); gap:10px } }
@media(max-width:640px) { .search,.days { width:100%; margin:0 } .tile { padding:12px } .tile b { font-size:23px } }
</style>
