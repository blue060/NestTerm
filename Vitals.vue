<script setup lang="ts">
import { Channel, invoke } from "@tauri-apps/api/core";
import { ref, onMounted, onBeforeUnmount } from "vue";
import { Activity, X, ArrowDown, ArrowUp } from "lucide-vue-next";
const props = defineProps<{ id: string; name: string }>();
defineEmits(["close", "retry"]);
type Sample = {
  cpu: number | null;
  swap: number;
  free: number;
  mem: number;
  available: number;
  disk: number;
  used: number;
  load: number;
  uptime: number;
  rx: number | null;
  tx: number | null;
};
const sample = ref<Sample>(),
  updated = ref(""),
  history = ref<number[]>([]),
  error = ref("");
function capacity(label: string) {
  const s = sample.value!;
  const [total, used] =
    label === "内存"
      ? [s.mem, s.mem - s.available]
      : label === "交换"
        ? [s.swap, s.swap - s.free]
        : [s.disk, s.used];
  return (
    (used / 1048576).toFixed(2) + " / " + (total / 1048576).toFixed(2) + " GiB"
  );
}
function rate(n: number | null) {
  return n === null
    ? "—"
    : n >= 1048576
      ? (n / 1048576).toFixed(1) + " MB/s"
      : (n / 1024).toFixed(1) + " KB/s";
}
onMounted(() => {
  const out = new Channel<Sample>();
  out.onmessage = (s) => {
    sample.value = s;
    updated.value = new Date().toLocaleTimeString();
    if (s.cpu != null) history.value = [...history.value.slice(-39), s.cpu];
  };
  invoke("monitor", { id: props.id, out }).catch((e) => {
    error.value = String(e);
    sample.value = undefined;
  });
});
onBeforeUnmount(
  () => void invoke("stop_monitor", { id: props.id }).catch(() => {}),
);
</script>
<template>
  <div class="vitals" role="region" aria-label="服务器监控">
    <div class="metrics">
    <div class="machine" :title="name">
      <Activity /><span>{{name}}</span>
    </div>
    <template v-if="sample">
      <div>
        CPU
        <strong>{{
          sample.cpu == null ? "—" : sample.cpu.toFixed(1) + "%"
        }}</strong><small>负载 {{ sample.load }}</small>
      </div>
      <svg class="chart" viewBox="0 0 195 32" preserveAspectRatio="none">
        <polyline
          fill="none"
          stroke="currentColor"
          stroke-width="1.6"
          :points="
            history
              .map((v, i) =>
                [(40 - history.length + i) * 5, 31 - v * 0.3].join(','),
              )
              .join(' ')
          "
        />
      </svg>
      <div
        v-for="(value, label) in {
          ...(sample.swap
            ? { 交换: 100 * (1 - sample.free / sample.swap) }
            : {}),
          内存: 100 * (1 - sample.available / sample.mem),
          '磁盘 /': (100 * sample.used) / sample.disk,
        }"
        :key="label"
        :title="capacity(label)"
      >
        {{ label
        }}<i
          ><b
            :style="{
              width: value + '%',
              background: Number(value) >= 90 ? 'var(--gold)' : undefined,
            }" /></i
        >{{ Math.round(Number(value)) }}%
      </div>
      <div class="rates">
        <ArrowDown />{{ rate(sample.rx) }}<ArrowUp />{{ rate(sample.tx) }}
      </div>
      <small
        >运行 {{ Math.floor(sample.uptime / 86400) }} 天
        {{ Math.floor(sample.uptime / 3600) % 24 }} 小时 · {{ updated }}</small
      >
    </template>
    <p v-else>
      {{ error || "正在读取 Linux 指标…"
      }}<button v-if="error" @click="$emit('retry')">重试监控</button>
    </p>
    </div>
    <button title="停止监控" @click="$emit('close')"><X /></button>
  </div>
</template>
<style scoped>
.vitals,.vitals div,.vitals button{display:flex;align-items:center;gap:6px}
.vitals{flex:none;min-width:0;white-space:nowrap;overflow-x:auto;gap:15px;padding:0 12px;min-height:36px;border-top:1px solid var(--line);background:var(--panel);font-size:12px;font-variant-numeric:tabular-nums;container-type:inline-size}
.machine span{max-width:110px;overflow:hidden;text-overflow:ellipsis}
.vitals .metrics{min-width:0;overflow-x:auto;gap:15px}
.metrics>*,.vitals>button{flex:none}
.vitals button{margin-left:auto;padding:4px}
p{margin:0;display:flex;align-items:center}
svg,strong{color:var(--accent)}
.chart{width:60px;height:20px;margin-left:-9px}
i,b{height:4px;border-radius:4px;display:block;background:var(--line)}
i{width:40px}
b{background:var(--accent)}
.rates svg:first-child{color:var(--mint)}
@container (max-width:1120px){.metrics>small{display:none}}
@container (max-width:600px){.vitals .metrics{gap:8px}}
@container (max-width:950px){.vitals div small,.machine span{display:none}}
@container (max-width:820px){.vitals i,.vitals .chart{display:none}}
@container (max-width:680px){.vitals .machine{display:none}}
</style>
