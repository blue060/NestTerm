<script setup lang="ts">
import { ref, computed, nextTick } from "vue";
import { invoke } from "@tauri-apps/api/core";
const props = defineProps<{
  items: {
    name: string;
    path: string;
    publicKey: string;
    fingerprint: string;
  }[];
  targets: {
    sid: string;
    name: string;
    host: string;
    user: string;
    port: number;
  }[];
}>();
const emit = defineEmits(["refresh"]);
const old = ref(""),
  next = ref(""),
  again = ref(""),
  src = ref(""),
  name = ref(""),
  target = ref(""),
  busy = ref(false),
  status = ref(""),
  shown = ref(false);
const key = computed(() => props.items.find((k) => k.path === src.value));
const server = computed(() =>
  props.targets.find((t) => t.sid === target.value),
);
const box = ref<HTMLDetailsElement>();
defineExpose({
  select(p: string) {
    if (busy.value) return;
    src.value = p;
    target.value = "";
    shown.value = true;
    status.value = "";
    old.value = next.value = again.value = "";
    nextTick(() => box.value?.scrollIntoView({ block: "nearest" }));
  },
});
async function convert() {
  if (
    !src.value ||
    !name.value ||
    next.value !== again.value ||
    next.value.length < 10
  ) {
    status.value = "请输入路径、新名称和一致的 10 位以上新口令";
    return;
  }
  busy.value = true;
  try {
    const pending = invoke<string>("convert_key", {
      src: src.value,
      name: name.value,
      pass: old.value,
      newPass: next.value,
    });
    old.value = next.value = again.value = "";
    const out = await pending;
    status.value = "已另存为 " + out;
    src.value = out;
    name.value = "";
    emit("refresh");
  } catch (e) {
    status.value = String(e);
  } finally {
    busy.value = false;
  }
}
async function deploy() {
  const s = server.value,
    k = key.value;
  if (!s || !k || busy.value) return;
  busy.value = true;
  try {
    const added = await invoke<boolean>("deploy_key", {
      id: s.sid,
      key: k.publicKey,
    });
    status.value =
      (added ? "已写入并校验" : "已存在，无需重复添加") +
      " · " +
      s.user +
      "@" +
      s.host;
  } catch (e) {
    status.value = String(e);
  } finally {
    busy.value = false;
  }
}
</script>
<template>
  <details
    ref="box"
    class="key-actions"
    :open="shown"
    @toggle="shown = ($event.target as HTMLDetailsElement).open"
  >
    <summary>转换私钥与部署公钥</summary>
    <fieldset :disabled="busy">
      <small
        >选择下方密钥或输入本机私钥绝对路径。OpenSSH 与 PKCS#8 PEM
        双向转换，另存加密副本。</small
      >
      <input
        v-model.trim="src"
        placeholder="源私钥绝对路径"
        autocomplete="off"
      />
      <div class="tools-row">
        <input v-model.trim="name" placeholder="新文件名" /><input
          v-model="old"
          type="password"
          autocomplete="new-password"
          placeholder="原口令（若有）"
        />
      </div>
      <div class="tools-row">
        <input
          v-model="next"
          type="password"
          autocomplete="new-password"
          placeholder="新口令，至少 10 位"
        /><input
          v-model="again"
          type="password"
          autocomplete="new-password"
          placeholder="重复新口令"
        /><button @click="convert">转换副本</button>
      </div>
      <template v-if="key"
        ><small>{{ key.name }} · {{ key.fingerprint }}</small>
        <div class="tools-row">
          <select v-model="target" aria-label="部署到 SFTP 用户">
            <option value="">选择已连接的 SFTP 会话</option>
            <option v-for="s in targets" :value="s.sid">
              {{ s.name }} · {{ s.user }}@{{ s.host }}:{{ s.port }}
            </option>
          </select>
          <button :disabled="!server" @click="deploy">部署公钥</button>
        </div>
        <small
          >将授予对应私钥登录权限，仅向所选账户的 ~/.ssh/authorized_keys
          追加公钥。</small
        ></template
      >
      <output>{{ busy ? "处理中…" : status }}</output>
    </fieldset>
  </details>
</template>
<style scoped>
summary {
  cursor: pointer;
  color: var(--accent);
}
fieldset {
  display: grid;
  gap: 9px;
  border: 0;
  margin: 8px 0;
  padding: 12px;
  background: var(--panel);
  border-radius: 8px;
  min-width: 0;
}
input,
select {
  min-width: 0;
  flex: 1;
}
output {
  overflow-wrap: anywhere;
}
</style>
