import { ref, shallowRef } from "vue";
import { live } from "./sessions";
export type Step = { wait: number; data: string };
export type Macro = { name: string; steps: Step[] };
export const recording = ref(""),
  playing = ref(""),
  draftSteps = shallowRef<Step[]>([]),
  macroNotice = ref("");
export const library = ref<Macro[]>(JSON.parse(localStorage.macros || "[]"));
let last = 0,
  size = 0,
  epoch = 0;
export function startRecording(sid: string) {
  if (!live.has(sid) || playing.value || recording.value) return;
  draftSteps.value = [];
  last = size = 0;
  recording.value = sid;
  macroNotice.value = "";
}
export function capture(sid: string, data: string) {
  if (recording.value !== sid || !data) return;
  const now = performance.now();
  if (size + data.length > 16384 || draftSteps.value.length >= 2048) {
    recording.value = "";
    macroNotice.value = "已达录制上限，请打开命令宏检查";
    return;
  }
  draftSteps.value.push({
    wait: last ? Math.min(30000, Math.round(now - last)) : 0,
    data,
  });
  size += data.length;
  last = now;
}
export function interrupt(sid: string) {
  if (recording.value === sid) recording.value = "";
  if (playing.value === sid) {
    epoch++;
    playing.value = "";
  }
}
export async function replay(sid: string, steps: Step[], speed: number) {
  const target = live.get(sid);
  if (!target || playing.value || recording.value || !steps.length) return;
  const run = ++epoch;
  playing.value = sid;
  macroNotice.value = "";
  try {
    for (const { data, wait } of steps) {
      if (wait > 0)
        await new Promise((resolve) =>
          setTimeout(resolve, Math.min(30000, wait) / speed),
        );
      if (run !== epoch || live.get(sid) !== target) return;
      await target.write(data);
    }
  } catch (e) {
    macroNotice.value = "回放中止 · " + String(e);
  } finally {
    if (run === epoch) playing.value = "";
  }
}
