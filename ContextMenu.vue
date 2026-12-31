<script setup lang="ts">
import { ref, onMounted, onBeforeUnmount } from "vue";
import { popup } from "./menu";
const box = ref<HTMLElement>();
const buttons = () =>
  Array.from(box.value!.querySelectorAll<HTMLButtonElement>("button:enabled"));
function close(restore = true) {
  const old = popup.value;
  popup.value = undefined;
  if (restore) old?.back();
}
function dismiss() {
  close(false);
}
onMounted(() => {
  const el = box.value!,
    p = popup.value!;
  el.style.left =
    Math.max(6, Math.min(p.x, innerWidth - el.offsetWidth - 6)) + "px";
  el.style.top =
    Math.max(6, Math.min(p.y, innerHeight - el.offsetHeight - 6)) + "px";
  buttons()[0]?.focus({ preventScroll: true });
  window.addEventListener("resize", dismiss);
  window.addEventListener("blur", dismiss);
});
onBeforeUnmount(() => {
  window.removeEventListener("resize", dismiss);
  window.removeEventListener("blur", dismiss);
});
function key(e: KeyboardEvent) {
  const list = buttons(),
    idx = list.indexOf(document.activeElement as HTMLButtonElement);
  if (e.key === "Escape" || e.key === "Tab") {
    e.preventDefault();
    close();
    return;
  }
  if (!["ArrowDown", "ArrowUp", "Home", "End"].includes(e.key)) return;
  e.preventDefault();
  list[
    e.key === "Home"
      ? 0
      : e.key === "End"
        ? list.length - 1
        : (idx + (e.key === "ArrowDown" ? 1 : -1) + list.length) % list.length
  ]?.focus();
}
</script>
<template>
  <Teleport to="body">
    <div
      class="menu-layer"
      @mousedown.self.prevent="close()"
      @contextmenu.prevent="close()"
      @keydown.stop="key"
    >
      <div v-if="popup" ref="box" role="menu" class="term-menu">
        <template v-for="item in popup.items" :key="item.label">
          <hr v-if="item.separator" />
          <button
            role="menuitem"
            :class="{ danger: item.danger }"
            :disabled="item.disabled"
            @pointermove="
              !item.disabled &&
              ($event.currentTarget as HTMLElement).focus({
                preventScroll: true,
              })
            "
            @click="
              close(false);
              item.run();
            "
          >
            <component :is="item.icon" />{{ item.label
            }}<small v-if="item.hint">{{ item.hint }}</small>
          </button></template
        >
      </div>
    </div></Teleport
  >
</template>
