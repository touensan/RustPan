<template>
  <figure class="day-bars" @mouseleave="active = -1">
    <div class="plot">
      <span v-for="tick in ticks" :key="tick.ratio" class="grid-line" :style="{ bottom: `${tick.ratio * 100}%` }"><i>{{ tick.label }}</i></span>
      <div class="bars" role="img" :aria-label="`${label}，${bars[0]?.label || ''} 至 ${bars[bars.length - 1]?.label || ''}，合计 ${format(sum)}`">
        <span v-for="(bar, index) in bars" :key="bar.label" class="bar-hit" :class="{ 'is-dense': bars.length > 60, 'is-active': active === index }" @mouseenter="active = index" @click="active = index"><b :style="{ height: bar.value ? `max(2px, ${bar.value / top * 100}%)` : '0' }" /></span>
      </div>
      <div v-if="active >= 0 && bars[active]" class="tip" :style="{ left: `${(active + .5) / bars.length * 100}%` }" :class="{ 'is-end': active > bars.length * .7, 'is-start': active < bars.length * .3 }"><strong>{{ format(bars[active].value) }}</strong><span>{{ bars[active].label }}</span></div>
    </div>
    <figcaption><span>{{ bars[0]?.label }}</span><span v-if="bars.length > 2">{{ bars[Math.floor(bars.length / 2)]?.label }}</span><span>{{ bars[bars.length - 1]?.label }}</span></figcaption>
  </figure>
</template>

<script setup lang="ts">
// 单一指标的按天柱形图。没有记录的日期按 0 画；超过一百天时每 7 天合并为一根。
import { computed, ref } from 'vue'

const props = defineProps<{ rows: { day: string; value: number }[]; days: number; label: string; format: (value: number) => string }>()
const active = ref(-1)
const bars = computed(() => {
  const known = new Map(props.rows.map(row => [String(row.day).slice(0, 10), Number(row.value) || 0]))
  const today = Date.now(), daily = Array.from({ length: props.days }, (_, index) => {
    const day = new Date(today - (props.days - 1 - index) * 86400000).toISOString().slice(0, 10)
    return { label: day, value: known.get(day) || 0 }
  })
  if (daily.length <= 100) return daily
  const weeks = []
  for (let end = daily.length; end > 0; end -= 7) { const part = daily.slice(Math.max(0, end - 7), end); weeks.unshift({ label: `${part[0].label} 起 7 天`, value: part.reduce((total, item) => total + item.value, 0) }) }
  return weeks
})
const sum = computed(() => bars.value.reduce((total, item) => total + item.value, 0))
const top = computed(() => {
  const highest = Math.max(1, ...bars.value.map(item => item.value)), unit = 10 ** Math.floor(Math.log10(highest))
  return [1, 2, 2.5, 5, 10].map(step => step * unit).find(step => step >= highest) || highest
})
const ticks = computed(() => [.5, 1].map(ratio => ({ ratio, label: props.format(top.value * ratio) })))
</script>

<style scoped lang="scss">
.day-bars { margin: 0; }
.plot { position: relative; height: 168px; margin-top: 18px; border-bottom: 1px solid var(--wy-border); }
.grid-line { position: absolute; right: 0; left: 0; height: 0; border-top: 1px solid var(--wy-line); pointer-events: none; }
.grid-line i { position: absolute; bottom: 3px; left: 0; color: var(--wy-muted); font-size: 11px; font-style: normal; line-height: 14px; }
.bars { position: relative; display: flex; height: 100%; padding-left: 52px; }
.bar-hit { display: flex; flex: 1 1 0; min-width: 0; align-items: flex-end; justify-content: center; padding: 0 1px; }
.bar-hit b { display: block; width: 100%; max-width: 22px; border-radius: 4px 4px 0 0; background: var(--wy-bar, #5b95ea); transition: background .12s; }
.bar-hit:hover b, .bar-hit.is-active b { background: var(--wy-accent-ink); }
.tip { position: absolute; z-index: 1; top: -14px; display: grid; gap: 1px; padding: 7px 11px; border-radius: 10px; background: var(--wy-surface); box-shadow: var(--wy-shadow-pop); transform: translateX(-50%); white-space: nowrap; pointer-events: none; }
.tip.is-start { transform: translateX(8px); }
.tip.is-end { transform: translateX(calc(-100% - 8px)); }
.tip strong { font-size: 14px; font-weight: 650; }
.tip span { color: var(--wy-muted); font-size: 12px; }
figcaption { display: flex; justify-content: space-between; margin-top: 6px; padding-left: 52px; color: var(--wy-muted); font-size: 12px; font-variant-numeric: tabular-nums; }
:global(html.dark .day-bars) { --wy-bar: #4f86d6; }
@media (max-width: 700px) { .plot { height: 138px; } .bars, figcaption { padding-left: 44px; } }
.bar-hit.is-dense { padding: 0 .5px; }
</style>
