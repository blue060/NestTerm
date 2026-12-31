<script setup lang="ts">
import { ref, onMounted } from "vue";
import { openDB } from "idb";
import { invoke } from "@tauri-apps/api/core";
const props = defineProps<{ value: string }>();
const emit = defineEmits(["show"]);
const when = ref(0),
  items = ref<number[]>([]),
  password = ref(""),
  msg = ref(""),
  busy = ref(false),
  confirm = ref(false);
const db = openDB("termnest-archive", 1, {
  upgrade(d) {
    d.createObjectStore("logs");
  },
});
async function reload() {
  items.value = ((await (await db).getAllKeys("logs")) as number[]).reverse();
}
onMounted(() => reload().catch(() => (msg.value = "本地归档不可用")));
async function run(action: string) {
  if (busy.value) return;
  if (action === "delete" && !confirm.value) {
    confirm.value = true;
    return;
  }
  confirm.value = false;
  busy.value = true;
  msg.value = "";
  const id = when.value;
  try {
    const store = await db;
    if (action === "delete") {
      await store.delete("logs", id);
      when.value = 0;
      await reload();
      emit("show", "");
      return;
    }
    const read = action === "read";
    const data = read ? await store.get("logs", id) : props.value;
    const pending = invoke<string>("log_archive", {
      read,
      data,
      secret: password.value,
    });
    password.value = "";
    const out = await pending;
    if (read) emit("show", out);
    else {
      await store.add("logs", out, Date.now());
      await reload();
      msg.value = "已加密归档到本机";
    }
  } catch (e) {
    msg.value = String(e);
  } finally {
    busy.value = false;
  }
}
</script>
<template>
  <div class="tools-row archive">
    <select
      :disabled="busy"
      v-model="when"
      @change="
        confirm = false;
        msg = '';
      "
    >
      <option :value="0">当前快照</option>
      <option v-for="i in items" :value="i">
        {{ new Date(i).toLocaleString() }}
      </option>
    </select>
    <input
      type="password"
      v-model="password"
      placeholder="独立归档口令，至少 12 位"
      autocomplete="new-password"
    />
    <button
      :disabled="busy || (!when && !value)"
      @click="run(when ? 'read' : 'save')"
    >
      {{ when ? "读取" : "加密保存" }}
    </button>
    <button v-if="when" :disabled="busy" @click="run('delete')">
      {{ confirm ? "确认删除" : "删除" }}
    </button>
  </div>
  <small v-if="msg">{{ msg }}</small>
</template>
