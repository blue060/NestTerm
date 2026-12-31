<script setup lang="ts">
import { ref, computed, nextTick } from "vue";
import { X, Plus, CircleDot, Play, Trash2 } from "lucide-vue-next";
import { live } from "./sessions";
import {
  library,
  draftSteps,
  recording,
  playing,
  startRecording,
  replay,
  type Step,
} from "./macros";
const props = defineProps<{ sid: string; initial?: number }>();
const emit = defineEmits(["close"]);
const index = ref(-1),
  title = ref(""),
  text = ref<string>(localStorage.macro || ""),
  speed = ref(1),
  msg = ref(""),
  raw = ref<Step[]>(draftSteps.value),
  confirm = ref(false);
const steps = computed(() =>
  raw.value.length
    ? raw.value
    : text.value
        .split(/\r?\n/)
        .filter((s) => s.trim())
        .map((data) => ({ data: data + "\r", wait: 0 })),
);
const preview = computed(() =>
  raw.value.map((s) => JSON.stringify(s.data).slice(1, -1)).join(""),
);
function select(i: number) {
  index.value = i;
  title.value = library.value[i]?.name || "";
  raw.value = library.value[i]?.steps || [];
  text.value = "";
  msg.value = "";
  confirm.value = false;
}
if (props.initial !== undefined && props.initial >= 0) select(props.initial);
function save() {
  if (
    !title.value.trim() ||
    !steps.value.length ||
    steps.value.reduce((n, s) => n + s.data.length, 0) > 16384
  ) {
    msg.value = "请填写名称和内容，长度上限 16384";
    return;
  }
  const next = library.value.slice();
  const i = index.value < 0 ? next.length : index.value;
  next[i] = { name: title.value.trim(), steps: steps.value };
  try {
    localStorage.macros = JSON.stringify(next);
    library.value = next;
    draftSteps.value = [];
    select(i);
    msg.value = "已保存";
  } catch {
    msg.value = "存储空间不足";
  }
}
function remove() {
  if (!confirm.value) {
    confirm.value = true;
    return;
  }
  library.value.splice(index.value, 1);
  localStorage.macros = JSON.stringify(library.value);
  select(-1);
}
function close() {
  emit("close");
  nextTick(() => live.get(props.sid)?.focus());
}
</script>
<template>
  <div class="studio">
    <header>
      命令宏<button @click="close"><X /></button>
    </header>
    <section>
      <div class="tools-row">
        <button @click="select(-1)"><Plus />新建</button
        ><select v-model="index" @change="select(index)">
          <option :value="-1">未保存</option>
          <option v-for="(m, i) in library" :value="i">
            {{ m.name }}
          </option></select
        ><button v-if="index >= 0" @click="remove">
          <Trash2 />{{ confirm ? "确认删除" : "删除" }}
        </button>
      </div>
      <input v-model="title" placeholder="宏名称" maxlength="64" />
      <small
        >录制会包含当前终端的输入和粘贴，包括不回显的密码。切换标签会停止。保存前请检查，本机明文保存，不参与同步。</small
      >
      <div v-if="draftSteps.length" class="tools-row">
        <button
          @click="
            select(-1);
            raw = draftSteps;
          "
        >
          查看刚录制的 {{ draftSteps.length }} 步</button
        ><button
          @click="
            draftSteps = [];
            select(-1);
          "
        >
          丢弃录制
        </button>
      </div>
      <textarea v-if="raw.length" readonly :value="preview" rows="6" /><textarea
        v-else
        v-model="text"
        rows="6"
        placeholder="每行一条命令，或点击下方按钮录制终端输入"
      />
      <div class="tools-row">
        {{ live.get(sid)?.name || "请先打开终端"
        }}<select v-model="speed" aria-label="回放速度">
          <option v-for="n in [0.5, 1, 2, 4]" :value="n">{{ n }} ×</option>
        </select>
      </div>
    </section>
    <div class="host-end">
      <span>{{ msg }}</span><button
        :disabled="
          !live.has(sid) || !!recording || !!playing || !!draftSteps.length
        "
        @click="
          startRecording(sid);
          close();
        "
      >
        <CircleDot />开始录制</button
      ><button @click="save">保存</button
      ><button
        class="primary"
        :disabled="!live.has(sid) || !steps.length || !!playing || !!recording"
        @click="
          replay(sid, steps, speed);
          close();
        "
      >
        <Play />回放
      </button>
    </div>
  </div>
</template>
