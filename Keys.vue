<script setup lang="ts">
import { ref, onMounted } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { X, Key, Copy, Trash2 } from "lucide-vue-next";
import { keyChange } from "./sync";
import KeyActions from "./KeyActions.vue";
const keyActions = ref<InstanceType<typeof KeyActions>>();
type KeyInfo = {
  name: string;
  path: string;
  publicKey: string;
  fingerprint: string;
};
const props = defineProps<{
  paths: string[];
  targets: {
    sid: string;
    name: string;
    host: string;
    user: string;
    port: number;
  }[];
}>();
const emit = defineEmits(["use", "edit", "close", "loaded"]);
const list = ref<KeyInfo[]>([]),
  action = ref("ed25519"),
  name = ref(""),
  pass = ref(""),
  repeat = ref(""),
  busy = ref(false),
  msg = ref(""),
  confirm = ref("");
async function manage(op: string, id = "") {
  if (busy.value) return;
  if (op === "remove" && confirm.value !== id) {
    confirm.value = id;
    return;
  }
  if (
    op !== "list" &&
    op !== "remove" &&
    (!id || pass.value !== repeat.value || pass.value.length < 10)
  ) {
    msg.value = "请输入名称，两次口令需一致且至少 10 位";
    return;
  }
  busy.value = true;
  msg.value = "";
  confirm.value = "";
  try {
    const request = invoke<KeyInfo[]>("manage_keys", {
      action: op,
      name: id,
      pass: op === "remove" || op === "list" ? "" : pass.value,
    });
    pass.value = repeat.value = "";
    list.value = await request;
    emit(
      "loaded",
      list.value.map((k) => k.path),
    );
    if (op !== "list") {
      if (op !== "remove") keyChange.value++;
      msg.value =
        op === "remove" ? "密钥已删除" : "已生成加密私钥，请妥善保管口令";
      name.value = "";
    }
  } catch (e) {
    msg.value = String(e);
  } finally {
    busy.value = false;
  }
}
async function copy(value: string) {
  try {
    await navigator.clipboard.writeText(value);
    msg.value = "已复制公钥";
  } catch {
    msg.value = "请选中公钥手动复制";
  }
}
onMounted(() => manage("list"));
</script>
<template>
  <div class="studio">
    <header>
      SSH 密钥管理器<button @click="emit('close')"><X /></button>
    </header>
    <section>
      <div class="tools-row">
        <input
          v-model.trim="name"
          placeholder="新密钥名称"
          maxlength="50"
        /><select v-model="action">
          <option value="ed25519">Ed25519</option>
          <option value="p256">ECDSA P-256</option>
          <option value="p384">ECDSA P-384</option>
          <option value="p521">ECDSA P-521</option>
          <option value="rsa">RSA 4096</option>
        </select>
      </div>
      <div class="tools-row">
        <input
          type="password"
          autocomplete="new-password"
          v-model="pass"
          placeholder="私钥口令，至少 10 位"
        /><input
          type="password"
          autocomplete="new-password"
          v-model="repeat"
          placeholder="再次输入"
        /><button
          class="primary"
          :disabled="busy"
          @click="manage(action, name)"
        >
          生成密钥
        </button>
      </div>
      <small
        >密钥保存在本机。勾选「我的密钥」后，可同步在此生成的加密私钥。删除本机密钥不会删除云端副本。</small
      >
      <KeyActions
        ref="keyActions"
        :items="list"
        :targets="targets"
        @refresh="manage('list')"
      />
      <article v-for="k in list" :key="k.path">
        <div class="tools-row">
          <Key /><b>{{ k.name }}</b
          ><button @click="keyActions?.select(k.path)">转换 / 部署</button
          ><button @click="copy(k.publicKey)"><Copy />公钥</button
          ><button @click="emit('use', k.path)">新建主机</button
          ><button
            :disabled="busy || paths.includes(k.path)"
            :title="paths.includes(k.path) ? '请先解除主机关联' : '删除'"
            @click="manage('remove', k.name)"
          >
            <Trash2 />{{ confirm === k.name ? "永久删除？" : "" }}
          </button>
        </div>
        <small>{{ k.fingerprint }}</small><small>{{ k.path }}</small
        ><input
          readonly
          :value="k.publicKey"
          @focus="($event.target as HTMLInputElement).select()"
        />
      </article>
      <button v-for="path in paths" @click="emit('edit', path)">
        <Key />{{ path }}
      </button>
    </section>
    <div class="host-end">
      <span>{{ busy ? "处理中…" : msg }}</span><button @click="emit('use', '')">
        引用现有私钥
      </button>
    </div>
  </div>
</template>
