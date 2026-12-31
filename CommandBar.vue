<script setup lang="ts">
import { ref, shallowRef, watch, nextTick, computed } from "vue";
import { Zap, Radio, X, Trash2, Plus, CornerDownLeft } from "lucide-vue-next";
import { live, deliver, type Target } from "./sessions";
const props = defineProps<{ active: string; order: string[] }>();
const mode = ref(""),
  line = ref(""),
  field = ref<HTMLInputElement>(),
  error = ref(""),
  busy = ref(false);
const chosen = shallowRef<Target[]>([]);
const entries = computed(() =>
  props.order
    .map((id, i) => ({ id, index: i + 1, t: live.get(id)! }))
    .filter((x) => x.t),
);
const saved = ref<string[]>(
  JSON.parse(localStorage.snippets || '["pwd","df -h","uptime"]'),
);
const categories = ref<[string, string][]>(
  JSON.parse(localStorage.commandGroups || "[]"),
);
const folder = ref(""),
  groups = computed(() => [
    ...new Set(categories.value.map((x) => x[1]).filter(Boolean)),
  ]);
const visible = computed(() =>
  folder.value
    ? saved.value.filter((c) =>
        categories.value.some(([k, g]) => k === c && g === folder.value),
      )
    : saved.value,
);
function assign(cmd: string, group: string) {
  categories.value = categories.value.filter(([key]) => key !== cmd);
  if (group.trim()) categories.value.push([cmd, group.trim()]);
  localStorage.commandGroups = JSON.stringify(categories.value);
}
function toggle(target: Target) {
  chosen.value = chosen.value.includes(target)
    ? chosen.value.filter((t) => t !== target)
    : [...chosen.value, target];
}
function persist(list: string[]) {
  localStorage.snippets = JSON.stringify(list);
  saved.value = list;
}
function open(kind: string) {
  mode.value = kind;
  line.value = "";
  error.value = "";
  chosen.value = [];
  if (kind) nextTick(() => field.value?.focus());
  else live.get(props.active)?.focus();
}
defineExpose({ open });
watch(
  () => props.active,
  () => {
    if (mode.value) open("");
  },
);
watch(
  () => [...live.values()],
  (v) => {
    if (
      chosen.value.some((t) => !v.includes(t)) ||
      (mode.value && !live.has(props.active))
    )
      open("");
  },
  { flush: "sync" },
);
async function send() {
  if (busy.value || !live.has(props.active)) return;
  const single = live.get(props.active);
  const targets = mode.value === "sync" ? chosen.value : single ? [single] : [];
  if (mode.value === "sync" && targets.length < 2) return;
  busy.value = true;
  error.value = "";
  try {
    await deliver(targets, line.value);
    line.value = "";
  } catch (e) {
    error.value = String(e);
    chosen.value = [];
  } finally {
    busy.value = false;
    await nextTick();
    if (mode.value) field.value?.focus();
  }
}
</script>
<template>
  <div class="command" v-if="mode" @keydown.esc="open('')">
    <div class="command-head">
      <button
        title="快捷命令"
        :class="{ on: mode === 'quick' }"
        @click="open('quick')"
      >
        <Zap />快捷命令
      </button>
      <button
        title="同步输入"
        :class="{ on: mode === 'sync' }"
        @click="open('sync')"
      >
        <Radio />同步输入
      </button>
      <small>{{
        mode === "sync"
          ? "仅发送下方单行命令，回车执行"
          : "命令保存在本机明文中，请勿保存密码"
      }}</small>
      <button title="关闭输入栏" @click="open('')"><X /></button>
    </div>
    <div class="targets" v-if="mode === 'sync'">
      <label v-for="x in entries" :key="x.id"
        ><input
          type="checkbox"
          :checked="chosen.includes(x.t)"
          @change="toggle(x.t)"
        />{{ x.index }} · {{ x.t.name }}</label
      >
      <small v-if="entries.length < 2">请先连接至少两个终端</small>
    </div>
    <div v-else class="snippets">
      <small class="recipient">{{ live.get(active)?.name || "未连接" }}</small>
      <input
        v-model.trim="folder"
        list="command-groups"
        class="cmd-folder"
        placeholder="全部分组"
      /><datalist id="command-groups">
        <option v-for="g in groups" :value="g" />
      </datalist>
      <button v-if="line && saved.includes(line)" @click="assign(line, folder)">
        移入{{ folder || "未分组" }}
      </button>
      <span v-for="cmd in visible" :key="cmd"
        ><button
          :title="cmd"
          @click="
            line = cmd;
            field?.focus();
          "
        >
          {{ cmd }}</button
        ><button
          title="移除命令"
          @click="
            assign(cmd, '');
            persist(saved.filter((s) => s !== cmd));
          "
        >
          <Trash2 /></button
      ></span>
    </div>
    <div class="sendline">
      <input
        ref="field"
        :disabled="busy"
        v-model="line"
        placeholder="输入命令，按 Enter 执行"
        autocomplete="off"
        spellcheck="false"
        @keydown.enter="
          !$event.isComposing &&
          $event.keyCode !== 229 &&
          !$event.repeat &&
          send()
        "
      />
      <button
        v-if="mode === 'quick'"
        title="保存命令"
        :disabled="!line.trim() || saved.includes(line)"
        @click="
          assign(line, folder);
          persist([...saved, line]);
        "
      >
        <Plus />保存
      </button>
      <button
        :class="mode === 'sync' ? 'warn' : 'primary'"
        :disabled="
          busy ||
          !line.trim() ||
          !live.has(active) ||
          (mode === 'sync' && chosen.length < 2)
        "
        @click="send"
      >
        <CornerDownLeft />{{
          mode === "sync" ? "发送到 " + chosen.length + " 个会话" : "执行"
        }}
      </button>
    </div>
    <small v-if="error" role="alert">{{ error }}</small>
  </div>
</template>
<style scoped>
.command {
  background: var(--panel);
  padding: 6px 12px 10px;
  border-top: 1px solid var(--line);
  font-size: 12px;
}
.command > div,
.snippets span,
label {
  display: flex;
  align-items: center;
  gap: 6px;
}
.command-head button:last-child {
  margin-left: auto;
}
.targets,
.snippets {
  overflow: auto;
  padding: 6px 0 9px;
}
label,
.snippets span {
  flex: none;
  background: var(--soft);
  border-radius: 4px;
  padding: 2px 6px;
  white-space: nowrap;
}
label:has(:checked),
.warn {
  background: var(--soft);
  color: var(--gold);
}
input[type="checkbox"] {
  width: auto;
}
.snippets button:first-child {
  max-width: 240px;
  display: block;
  text-overflow: ellipsis;
  overflow: hidden;
}
.sendline input,
.snippets {
  font-family: var(--mono);
}
.sendline input {
  flex: 1;
}
.on {
  color: var(--accent);
}
button:disabled {
  opacity: 0.5;
}
.recipient {
  color: var(--accent);
  flex: none;
  max-width: 38%;
  text-overflow: ellipsis;
  overflow: hidden;
  white-space: nowrap;
}
.command-head small {
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}
</style>
