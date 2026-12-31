<script setup lang="ts">
import { ref, onBeforeUnmount, watch } from "vue";
import { Channel, invoke } from "@tauri-apps/api/core";
import { Waypoints, X } from "lucide-vue-next";
import { live } from "./sessions";
const props = defineProps<{
  tab: {
    sid: string;
    target?: string;
    targetPort?: number;
    retry: object | null;
    stored: boolean;
    host: string;
  };
}>();
const kind = ref("local"),
  open = ref(false),
  host = ref(props.tab.target || "127.0.0.1"),
  port = ref(props.tab.targetPort || 5432),
  local = ref(0),
  bound = ref(0),
  busy = ref(false),
  msg = ref("");
let active = "";
function stop() {
  const id = active;
  active = "";
  bound.value = 0;
  msg.value = "";
  if (id)
    void invoke("stop_forward", { id }).catch((e) => (msg.value = String(e)));
}
async function start() {
  if (busy.value || active || !props.tab.retry || !live.has(props.tab.sid))
    return;
  const id = crypto.randomUUID();
  active = id;
  busy.value = true;
  msg.value = "";
  const out = new Channel<string>();
  out.onmessage = (text) => {
    if (active === id) msg.value = text;
  };
  try {
    const result = await invoke<number>("start_forward", {
      id,
      kind: kind.value,
      local: local.value,
      host: host.value,
      port: port.value,
      profile: props.tab.retry,
      stored: props.tab.stored,
      out,
    });
    if (active !== id) {
      await invoke("stop_forward", { id });
      return;
    }
    bound.value = result;
  } catch (e) {
    active = "";
    msg.value = String(e);
  } finally {
    busy.value = false;
  }
}
watch(
  () => live.has(props.tab.sid),
  (ok) => {
    if (!ok) stop();
  },
  { flush: "sync" },
);
onBeforeUnmount(stop);
</script>
<template>
  <button :class="{ running: bound }" title="本地端口转发" @click="open = true">
    <Waypoints />{{ bound || "" }}
  </button>
  <div
    class="veil"
    v-if="open"
    @click.self="open = false"
    @keydown.esc="open = false"
  >
    <form @submit.prevent="start">
      <header>
        端口转发<button type="button" @click="open = false"><X /></button>
      </header>
      <small
        >{{
          kind === "remote"
            ? "请求服务器仅在 127.0.0.1 监听，转到本机回环端口。请确认服务端 GatewayPorts 策略。"
            : kind === "dynamic"
              ? "仅在本机 127.0.0.1 提供无认证 SOCKS5 TCP 代理，本机其他进程也可访问。"
              : "仅监听本机 127.0.0.1，目标由 SSH 服务器访问。"
        }}关闭终端或断线时停止。</small
      >
      <fieldset :disabled="!!bound || busy">
        <label
          >类型<select v-model="kind">
            <option value="local">本地转发</option>
            <option value="remote">远程转发</option>
            <option value="dynamic">动态转发 · SOCKS5</option>
          </select></label
        >
        <label
          >{{ kind === "remote" ? "远程" : "本地" }}监听端口 · 0 自动分配<input
            type="number"
            required
            min="0"
            max="65535"
            v-model.number="local"
        /></label>
        <label v-if="kind === 'local'"
          >目标地址<input required v-model.trim="host"
        /></label>
        <label v-if="kind !== 'dynamic'"
          >{{ kind === "remote" ? "本机" : "目标" }}端口<input
            type="number"
            required
            min="1"
            max="65535"
            v-model.number="port"
        /></label>
      </fieldset>
      <small v-if="!tab.retry">需使用已保存凭据或无口令私钥重新登录</small>
      <small v-if="msg">{{ msg }}</small>
      <template v-if="bound"
        ><b
          >127.0.0.1:{{ bound }} →
          {{
            kind === "dynamic"
              ? "SOCKS5"
              : (kind === "remote" ? "本机" : host) + ":" + port
          }}</b
        ><button type="button" @click="stop">停止转发</button></template
      >
      <button
        v-else
        class="primary"
        :disabled="busy || !tab.retry || !live.has(tab.sid)"
      >
        开始监听
      </button>
    </form>
  </div>
</template>
<style scoped>
.running {
  color: var(--accent);
}
form {
  font-size: 13px;
  color: var(--text);
}
</style>
