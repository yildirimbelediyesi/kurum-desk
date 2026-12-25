<template>
  <div class="ops-page health-detail-page">
    <header class="page-header">
      <div class="heading">
        <el-button :icon="ArrowLeft" @click="router.push('/health')">{{ t('common.back') }}</el-button>
        <div>
          <h2>{{ pc?.host_name || t('health.computer') }}</h2>
          <p v-if="pc" class="page-caption">{{ pc.isletim }} · {{ t('health.lastData') }}: {{ formatTime(pc.son_gorulme * 1000, locale) }}</p>
        </div>
      </div>
      <div class="ops-actions">
        <el-select v-model="hours" class="hours" :aria-label="t('health.range')" @change="load">
          <el-option v-for="h in [1, 24, 168, 720]" :key="h" :value="h" :label="t('health.h' + h)" />
        </el-select>
        <router-link v-if="pc?.device_id" :to="'/devices/' + pc.device_id"><el-button>{{ t('health.openDevice') }}</el-button></router-link>
        <el-button type="primary" :icon="Refresh" :loading="loading" @click="load">{{ t('common.refresh') }}</el-button>
      </div>
    </header>
    <el-result v-if="error" icon="warning" :title="error">
      <template #extra><el-button @click="load">{{ t('ops.retry') }}</el-button></template>
    </el-result>
    <div v-else-if="data" v-loading="loading" class="sections">
      <el-card shadow="never">
        <template #header>{{ t('health.events') }}</template>
        <HealthEvent v-for="e in shownEvents" :key="e.zaman + e.tur + e.program + e.yol + e.ayrinti" :event="e" />
        <el-button v-if="data.olaylar.length > shownEvents.length" link type="primary" @click="allEvents = true">{{ t('health.showAll') }} ({{ data.olaylar.length }})</el-button>
        <div v-if="!data.olaylar.length" class="dim">{{ t('health.noEvents') }}</div>
      </el-card>
      <div class="charts">
        <HealthChart :title="t('health.loadTitle')" :rows="data.seri" :step="data.adim" :max="100" :format="v => percent(v, locale)" :lines="[['cpu', t('health.cpu')], ['ram', t('health.ram')]]" />
        <HealthChart :title="t('health.networkTitle')" :rows="data.seri" :step="data.adim" :format="v => bytes(v, locale)" :lines="[['alinan', t('health.received')], ['gonderilen', t('health.sent')]]" />
        <HealthChart :title="t('health.delayTitle')" :rows="data.seri" :step="data.adim" :format="ms" :lines="[['gecit', t('health.gateway')], ['dns', t('health.dns')], ['sunucu', t('health.server')]]" />
        <HealthChart :title="t('health.diskTitle')" :rows="data.seri" :step="data.adim" :format="ms" :lines="[['disk_bekleme', t('health.wait')]]" />
      </div>
      <el-card shadow="never">
        <template #header>{{ t('health.programs') }}</template>
        <el-table :data="data.programlar" max-height="430" :default-sort="{ prop:'cpu_ort', order:'descending' }">
          <el-table-column prop="program" :label="t('health.program')" min-width="190" sortable />
          <el-table-column prop="cpu_ort" :label="t('health.cpuAvg')" min-width="140" sortable align="right"><template #default="{ row }">{{ percent(row.cpu_ort, locale, 1) }}</template></el-table-column>
          <el-table-column prop="cpu_enb" :label="t('health.cpuMax')" min-width="145" sortable align="right"><template #default="{ row }">{{ percent(row.cpu_enb, locale, 1) }}</template></el-table-column>
          <el-table-column v-for="[key, label] in amounts" :key="key" :prop="key" :label="t('health.' + label)" min-width="135" sortable align="right"><template #default="{ row }">{{ bytes(row[key], locale) }}</template></el-table-column>
          <template #empty>{{ t('health.noSeries') }}</template>
        </el-table>
        <p class="page-caption">{{ t('health.programsHint') }}</p>
      </el-card>
      <el-card shadow="never">
        <template #header>{{ t('health.extensions') }}</template>
        <el-table :data="data.eklentiler" max-height="430">
          <el-table-column prop="tarayici" :label="t('health.browser')" width="120" />
          <el-table-column prop="ad" :label="t('health.extension')" min-width="230"><template #default="{ row }">{{ row.ad || row.eklenti_id }} <el-tag v-if="!row.magazadan" type="danger">{{ t('health.outsideStore') }}</el-tag></template></el-table-column>
          <el-table-column prop="surum" :label="t('health.version')" width="140" />
          <el-table-column :label="t('health.access')" min-width="210"><template #default="{ row }">{{ t(row.tum_siteler ? 'health.allSites' : 'health.limited') }}</template></el-table-column>
          <template #empty>{{ t('health.noExtensions') }}</template>
        </el-table>
      </el-card>
    </div>
    <div v-else v-loading="true" class="waiting" />
  </div>
</template>

<script setup>
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRoute, useRouter } from 'vue-router'
import { ArrowLeft, Refresh } from '@element-plus/icons-vue'
import { getComputer } from '../api/health.js'
import { bytes, percent } from '../utils/health.js'
import { formatTime } from '../utils/deviceStatus.js'
import HealthChart from '../components/HealthChart.vue'
import HealthEvent from '../components/HealthEvent.vue'

const { t, locale } = useI18n()
const router = useRouter()
const id = String(useRoute().params.id)
const data = ref(null), hours = ref(24), loading = ref(false), error = ref(''), allEvents = ref(false)
const pc = computed(() => data.value?.bilgisayar)
const shownEvents = computed(() => allEvents.value ? data.value.olaylar : data.value.olaylar.slice(0, 6))
const amounts = [['ram_enb', 'ramMax'], ['disk', 'diskTotal'], ['internet', 'internet'], ['kurum_ici', 'internal']]
const ms = v => v.toLocaleString(locale.value, { maximumFractionDigits:1 }) + ' ms'
let alive = true, seq = 0
async function load() {
  const request = ++seq
  loading.value = true
  try {
    const result = await getComputer(id, hours.value)
    if (!alive || request !== seq) return
    data.value = result
    error.value = ''
  } catch (e) {
    if (alive && request === seq) error.value = t(e.code === 'MONITORING_DISABLED' ? 'health.disabled' : e.status === 404 ? 'health.missing' : 'health.failed')
  } finally {
    if (request === seq) loading.value = false
  }
}
onMounted(load)
onUnmounted(() => { alive = false })
</script>

<style scoped>
.heading { display:flex; align-items:center; gap:14px; min-width:0 }
.hours { width:150px }
.sections { display:grid; gap:16px; grid-template-columns:minmax(0,1fr) }
.charts { display:grid; gap:16px; grid-template-columns:repeat(2,minmax(0,1fr)) }
.waiting { height:240px }
@media(max-width:1000px) { .charts { grid-template-columns:minmax(0,1fr) } }
</style>
