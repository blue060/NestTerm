<script setup lang="ts">
import { ref, onMounted, onBeforeUnmount } from "vue";
const grip = ref<HTMLElement>(),
  width = ref(238),
  limit = ref(480),
  dragging = ref(false);
let saved = Number(localStorage.sidebarWidth) || 0,
  frame = 0,
  pointer = -1,
  start = 0,
  origin = 0;
function apply(value: number) {
  width.value = Math.min(limit.value, Math.max(210, Math.round(value)));
  grip.value?.parentElement?.style.setProperty("width", width.value + "px");
}
function layout() {
  limit.value = Math.max(210, Math.min(520, window.innerWidth - 480));
  apply(saved || (window.innerWidth <= 940 ? 219 : 238));
}
function commit() {
  saved = width.value;
  localStorage.sidebarWidth = String(saved);
}
function reset() {
  saved = 0;
  localStorage.removeItem("sidebarWidth");
  layout();
}
function begin(e: PointerEvent) {
  if (pointer !== -1 || e.button !== 0 || !e.isPrimary) return;
  grip.value?.setPointerCapture(e.pointerId);
  pointer = e.pointerId;
  origin = width.value;
  start = e.clientX;
  dragging.value = true;
  document.documentElement.classList.add("sizing");
}
function move(e: PointerEvent) {
  if (pointer !== e.pointerId) return;
  cancelAnimationFrame(frame);
  frame = requestAnimationFrame(() => apply(origin + e.clientX - start));
}
function end(e?: PointerEvent) {
  if (pointer === -1 || (e && pointer !== e.pointerId)) return;
  cancelAnimationFrame(frame);
  pointer = -1;
  dragging.value = false;
  document.documentElement.classList.remove("sizing");
  if (e?.type === "pointerup") {
    apply(origin + e.clientX - start);
    commit();
  } else layout();
}
function key(e: KeyboardEvent) {
  if (e.key === "Enter") {
    reset();
    return;
  }
  const delta = e.shiftKey ? 40 : 10;
  const v = (
    {
      ArrowLeft: width.value - delta,
      ArrowRight: width.value + delta,
      Home: 210,
      End: limit.value,
    } as Record<string, number>
  )[e.key];
  if (typeof v === "number") {
    e.preventDefault();
    apply(v);
    commit();
  }
}
const blur = () => end();
onMounted(() => {
  layout();
  window.addEventListener("resize", layout);
  window.addEventListener("blur", blur);
});
onBeforeUnmount(() => {
  end();
  window.removeEventListener("resize", layout);
  window.removeEventListener("blur", blur);
});
</script>
<template>
  <div
    class="side-grip"
    ref="grip"
    role="separator"
    aria-orientation="vertical"
    aria-label="主机侧栏宽度"
    :aria-valuenow="width"
    :aria-valuemax="limit"
    :aria-valuemin="210"
    tabindex="0"
    title="拖动调整侧栏宽度 · 双击复位"
    @pointerdown.prevent="begin"
    @pointermove="move"
    @pointerup="end"
    @pointercancel="end"
    @lostpointercapture="end"
    @dblclick="reset"
    @keydown="key"
  >
    <span v-if="dragging">{{ width }} px</span>
  </div>
</template>
<style>
aside {
  position: relative;
  flex: none;
  container-type: inline-size;
}
.side-grip {
  position: absolute;
  right: -5px;
  top: 0;
  bottom: 0;
  width: 9px;
  z-index: 5;
  cursor: col-resize;
  touch-action: none;
  outline: none;
}
.side-grip::after {
  content: "";
  position: absolute;
  inset: 0 3px;
  border-radius: 3px;
}
.side-grip:is(:hover, :focus-visible)::after,
.sizing .side-grip::after {
  background: var(--accent);
}
.side-grip span {
  position: absolute;
  top: 50%;
  right: 14px;
  background: var(--button);
  color: white;
  padding: 3px 8px;
  border-radius: 5px;
  white-space: nowrap;
  font-variant-numeric: tabular-nums;
}
.sizing * {
  cursor: col-resize !important;
  user-select: none !important;
}
@container (max-width:235px) {
  aside.mac header .brand,
  .tree-label small {
    display: none;
  }
  .tree-label button {
    padding-inline: 3px;
  }
  .tree-top {
    padding-inline: 6px;
  }
  .row {
    padding-left: 6px;
  }
}
</style>
