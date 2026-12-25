<template>
  <el-card shadow="never" class="health-chart">
    <template #header>{{ title }}</template>
    <div v-if="!hasData" class="empty">{{ t('health.noSeries') }}</div>
    <div v-show="hasData" ref="canvas" class="canvas" role="img" :aria-label="title" />
  </el-card>
</template>

<script setup>
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import { GRAFIK_RENKLERI } from '../marka.js'
import { useI18n } from 'vue-i18n'
import { init, use } from 'echarts/core'
import { LineChart } from 'echarts/charts'
import { GridComponent, LegendComponent, TooltipComponent } from 'echarts/components'
import { CanvasRenderer } from 'echarts/renderers'

use([LineChart, GridComponent, LegendComponent, TooltipComponent, CanvasRenderer])
// lines: [[key, label]]; step: seconds between points, a longer gap breaks the line
const props = defineProps({ title:String, rows:Array, lines:Array, step:Number, format:Function, max:Number })
const { t, locale } = useI18n()
const canvas = ref(null)
const hasData = computed(() => props.rows.some(r => props.lines.some(([k]) => r[k] != null)))
let chart
const observer = new ResizeObserver(() => chart?.resize())

function points(key) {
  const out = []
  let previous
  for (const r of props.rows) {
    if (r[key] == null) continue
    // Delays are measured every 5 minutes, so allow for that before breaking the line.
    if (previous && r.t - previous > Math.max(props.step * 3, 900)) out.push([(previous + props.step) * 1000, null])
    out.push([r.t * 1000, r[key]])
    previous = r.t
  }
  return out
}
function draw() {
  if (!canvas.value || !hasData.value) return
  if (!chart) chart = init(canvas.value)
  chart.setOption({
    animationDuration:200,
    textStyle:{ fontFamily:'Segoe UI, sans-serif' },
    color:GRAFIK_RENKLERI,
    tooltip:{ trigger:'axis', renderMode:'richText', confine:true,
      formatter:items => [new Date(items[0].value[0]).toLocaleString(locale.value, { day:'2-digit', month:'2-digit', hour:'2-digit', minute:'2-digit', hour12:false }),
        ...items.filter(i => i.value[1] != null).map(i => i.seriesName + '  ' + props.format(i.value[1]))].join('\n') },
    legend:{ show:props.lines.length > 1, top:0, left:0, itemWidth:18, itemGap:16, textStyle:{ color:'#526480' } },
    grid:{ top:props.lines.length > 1 ? 40 : 14, left:8, right:18, bottom:4, containLabel:true },
    xAxis:{ type:'time', axisLine:{ lineStyle:{ color:'#e1e7ef' } }, axisLabel:{ color:'#70829a', hideOverlap:true,
      formatter:{ hour:'{HH}:{mm}', minute:'{HH}:{mm}', day:'{dd}.{MM}', month:'{dd}.{MM}', year:'{dd}.{MM}' } } },
    yAxis:{ type:'value', min:0, max:props.max, splitNumber:4, axisLabel:{ color:'#70829a', formatter:v => props.format(v) }, splitLine:{ lineStyle:{ color:'#e7edf5', type:'dashed' } } },
    series:props.lines.map(([key, label], i) => ({ type:'line', name:label, data:points(key), showSymbol:props.rows.length < 4, symbolSize:5,
      lineStyle:{ width:2 }, areaStyle:i ? undefined : { opacity:.07 } })),
  }, true)
}
watch(() => [props.rows, locale.value], async () => { await nextTick(); draw() })
onMounted(() => { observer.observe(canvas.value); draw() })
onUnmounted(() => { observer.disconnect(); chart?.dispose() })
</script>

<style scoped>
.canvas, .empty { height:210px; width:100% }
.empty { display:grid; place-content:center; color:var(--muted) }
</style>
