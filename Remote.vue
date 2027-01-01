<script setup lang="ts">
import { onMounted, ref, reactive, computed, onBeforeUnmount, nextTick, watch } from "vue";
import { invoke, Channel } from "@tauri-apps/api/core";
import {
  Monitor,
  Folder,
  FileText,
  Cloud,
  ArrowUp,
  RefreshCw,
  Download,
  Trash2,
  Upload,
  FolderPlus,
  Unplug,
} from "lucide-vue-next";
const props = defineProps<{
  tab: { sid: string; restored?:{id:string;label:string;up:boolean;paused:boolean}[]; remoteKind?: string; name: string };
  primary: boolean;
  visible: boolean;
  compact: boolean;
}>();
const persist=ref(false), restored=props.tab.restored;
const kind = props.tab.remoteKind!,
  vnc = kind === "VNC",
  s3 = kind === "S3";
const config = reactive({
  kind,
  host: "",
  port: vnc ? 5900 : 21,
  user: "",
  secret: "",
  bucket: "",
  region: "us-east-1",
});
type Entry = { name: string; dir: boolean; size: number };
const path = ref(""),
  rows = ref<Entry[]>([]),
  connected = ref(false),
  busy = ref(false),
  msg = ref(""),
  filter = ref(""),
  mkdir = ref(""),
  creating = ref(false),
  remove = ref<Entry>(),
  scaled = ref(true),
  quality = ref(6),
  screen = ref<HTMLElement>(),
  view = ref(false);
const visibleRows = computed(() =>
  rows.value.filter((r) =>
    r.name.toLowerCase().includes(filter.value.toLowerCase()),
  ),
);
function openLabel() {
  props.tab.name = config.kind + " · " + (s3 ? config.bucket : config.host);
}
async function run(op = "list", name = "", to = path.value) {
  if (busy.value) return;
  busy.value = true;
  msg.value = "";
  remove.value = undefined;
  const request = { ...config, path: to, op, name };
  try {
    const result = await invoke<Entry[]>("storage", { request });
    rows.value =
      op === "list"
        ? result
        : await invoke<Entry[]>("storage", {
            request: { ...request, op: "list", name: "" },
          });
    path.value = to;
    filter.value = mkdir.value = "";
    creating.value = false;
    connected.value = true;
    openLabel();
  } catch (e) {
    msg.value = String(e);
  } finally {
    busy.value = false;
  }
}
type Tick = { name: string; offset: number; size: number; done: number };
type Task = {
  id: string;
  label: string;
  up: boolean;
  state: string;
  detail: string;
  tick?: Tick;
  controlling?: boolean;
};
const tasks = ref<Task[]>([]);
const pending = computed(() => tasks.value.some((t) => t.state !== "完成"));
const emit = defineEmits(["close-warning"]);
watch(pending, value => emit("close-warning", value
  ? "关闭标签将取消未完成的传输，并从队列中移除这些任务。"
  : ""));
let pumping = false,
  disposed = false;
async function enqueue(up: boolean, folder: boolean, row?: Entry) {
  if (busy.value) return;
  busy.value = true;
  msg.value = "";
  try {
    const pairs = await invoke<[string, string][]>("storage_add", {
      request: {
        ...config,
        path: path.value,
        name: row?.name || "",
        op: "list",
      },
      up,
      folder,
      persist:persist.value,
      size: row?.size || 0,
    });
    for (const [id, label] of pairs) {
      if (disposed) {
        void invoke("storage_stop", { id, cancel: true });
        continue;
      }
      tasks.value.push({ id, label, up, state: "等待", detail: "" });
    }
    void pump();
  } catch (e) {
    msg.value = String(e);
  } finally {
    busy.value = false;
  }
}
async function pump() {
  if (pumping || disposed) return;
  pumping = true;
  try {
    while (!disposed) {
      const t = tasks.value.find((v) => v.state === "等待");
      if (!t) break;
      t.state = "传输中";
      t.detail = "";
      const out = new Channel<Tick>();
      out.onmessage = (tick) => {
        t.tick = tick;
      };
      try {
        const files = await invoke<number>("storage_run", { id: t.id, out });
        t.state = "完成";
        t.detail = files + " 个文件" + (t.up ? "" : " · 下载目录");
        if (!restored && t.up && !busy.value && !disposed) await run();
      } catch (e) {
        t.state = String(e) === "已暂停" ? "已暂停" : "失败";
        t.detail = t.state === "失败" ? String(e) : "";
      }
    }
  } finally {
    pumping = false;
  }
}
async function control(t: Task, op: string) {
  if (t.controlling && !disposed) return;
  if (op === "继续") {
    t.state = "等待";
    void pump();
    return;
  }
  const before = t.state;
  const cancel = op === "取消";
  const waiting = cancel ? "正在取消" : "正在暂停";
  t.controlling = true;
  t.state = waiting;
  msg.value = "";
  try {
    await invoke("storage_stop", { id: t.id, cancel });
    if (cancel) tasks.value = tasks.value.filter((v) => v.id !== t.id);
    else if (before === "等待" && t.state === waiting) t.state = "已暂停";
  } catch (error) {
    msg.value = op + "失败：" + String(error);
    if (t.state === waiting) t.state = before;
    if (t.state === "等待") void pump();
  } finally {
    t.controlling = false;
  }
}
onMounted(()=>{
 if(!restored)return
 connected.value=true
 tasks.value=restored.map(t=>({...t,state:t.paused?"已暂停":"等待",detail:""}))
 void pump()
})
function amount(n: number) {
  return n < 1024
    ? n + " B"
    : n < 1048576
      ? (n / 1024).toFixed(1) + " KiB"
      : (n / 1048576).toFixed(1) + " MiB";
}
function toggleScale() {
  scaled.value = !scaled.value;
  rfb.scaleViewport = scaled.value;
  rfb.clipViewport = false;
  rfb.focus();
}
let session = "",
  rfb: any;
function end() {
  const id = session;
  session = "";
  if (id)
    void invoke("vnc_io", { id, close: true, data: null }).catch(() => {});
  rfb?.disconnect();
  rfb = null;
  connected.value = false;
  busy.value = false;
  tasks.value = [];
  config.secret = "";
  props.tab.name = kind;
  path.value = "";
  rows.value = [];
  remove.value = undefined;
  creating.value = false;
  msg.value = "";
}
onBeforeUnmount(() => {
  disposed = true;
  for (const t of tasks.value) if (t.state !== "完成") control(t, "取消");
  end();
});
async function connect() {
  if (!vnc) return run();
  const id = (session = crypto.randomUUID());
  connected.value = busy.value = true;
  msg.value = "";
  function stop(reason: string) {
    if (id === session) {
      end();
      msg.value = reason;
    }
  }
  try {
    const { default: RFB } = await import("@novnc/novnc");
    await nextTick();
    if (session !== id) return;
    let queue = Promise.resolve();
    function send(data: number[] | null) {
      queue = queue
        .then(async () => {
          if (session === id)
            await invoke("vnc_io", { id, close: false, data });
        })
        .catch((e) => stop(String(e)));
    }
    const socket = {
      readyState: 0,
      binaryType: "arraybuffer",
      protocol: "",
      onopen() {},
      onmessage(_event: { data: ArrayBuffer }) {},
      onerror() {},
      onclose(_event: { code: number }) {},
      send(data: Uint8Array) {
        send(Array.from(data));
      },
      close() {
        this.readyState = 3;
        queueMicrotask(() => this.onclose({ code: 1000 }));
      },
    };
    const out = new Channel<ArrayBuffer>();
    out.onmessage = (data) => {
      if (session !== id) return;
      try {
        if (!socket.readyState) {
          socket.readyState = 1;
          socket.onopen();
        }
        socket.onmessage({ data });
        send(null);
      } catch (e) {
        stop(String(e));
      }
    };
    rfb = new RFB(screen.value, socket, {
      credentials: { username: config.user, password: config.secret },
    });
    rfb.scaleViewport = scaled.value;
    rfb.qualityLevel = quality.value;
    rfb.viewOnly = view.value;
    rfb.addEventListener("connect", () => {
      if (session === id) {
        busy.value = false;
        openLabel();
        if (props.visible) rfb.focus();
      }
    });
    rfb.addEventListener("disconnect", () => stop("远程桌面已断开"));
    rfb.addEventListener("securityfailure", () => stop("VNC 认证失败"));
    rfb.addEventListener("credentialsrequired", () => stop("请填写 VNC 凭据"));
    await invoke("vnc_open", { id, host: config.host, port: config.port, out });
    stop("服务端已关闭连接");
  } catch (e) {
    stop(String(e));
  }
}
</script>
<template>
  <div class="remote">
    <form v-if="!connected" @submit.prevent="connect">
      <div class="identity">
        <component :is="vnc ? Monitor : s3 ? Cloud : Folder" /><strong>{{
          vnc ? "VNC 远程桌面" : s3 ? "S3 对象存储" : "FTP / FTPS 文件管理"
        }}</strong>
      </div>
      <fieldset :disabled="busy">
        <label v-if="!s3&&!vnc">协议<select v-model="config.kind"><option value="FTP">FTP · 明文</option><option value="FTPS">FTPS · 显式 TLS</option></select></label>
        <div class="line">
          <label
            >{{ s3 ? "服务端点" : "主机"
            }}<input
              required
              v-model.trim="config.host"
              :placeholder="
                s3 ? 'https://s3.us-east-1.amazonaws.com' : '主机名或 IP'
              "
          /></label>
          <label class="port" v-if="!s3"
            >端口<input
              required
              type="number"
              min="1"
              max="65535"
              v-model.number="config.port"
          /></label>
        </div>
        <div class="line" v-if="s3">
          <label>存储桶<input required v-model.trim="config.bucket" /></label
          ><label>区域<input required v-model.trim="config.region" /></label>
        </div>
        <label
          >{{ s3 ? "Access Key ID" : vnc ? "用户名（可选）" : "用户名"
          }}<input :required="!vnc" autocomplete="off" v-model="config.user"
        /></label>
        <label
          >{{ s3 ? "Secret Access Key" : "密码"
          }}<input type="password" autocomplete="off" v-model="config.secret"
        /></label>
        <small
          >{{
            vnc
              ? "请在可信网络或 SSH 隧道内使用。"
              : s3
                ? "使用路径式访问，建议使用 HTTPS。"
                : config.kind==="FTPS" ? "证书校验开启，控制与数据通道均加密。" : "FTP 明文传输密码和文件，请仅在可信网络中使用。"
          }}</small
        >
        <label v-if="!vnc" style="display:flex;flex-direction:row;align-items:center"><input style="width:auto" type="checkbox" v-model="persist"/>加密保存未完成队列和凭据，重启自动续传</label>
        <button class="go">{{ busy ? "连接中…" : "连接" }}</button>
      </fieldset>
    </form>
    <template v-else>
      <div v-if="!restored" class="remote-bar">
        <template v-if="vnc"
          ><Monitor />{{ config.host }}<span style="flex: 1"></span>
          <label
            ><input
              type="checkbox"
              v-model="view"
              @change="rfb.viewOnly = view"
              :disabled="busy"
            />只读</label
          >
          <button :disabled="busy" @click="toggleScale">
            {{ scaled ? "原始大小" : "适应窗口" }}
          </button>
          <select
            aria-label="画面质量"
            v-model.number="quality"
            :disabled="busy"
            @change="rfb.qualityLevel = quality"
          >
            <option :value="3">流畅</option>
            <option :value="6">均衡</option>
            <option :value="9">高清</option>
          </select>
          <button :disabled="busy || view" @click="rfb.sendCtrlAltDel()">
            Ctrl Alt Del
          </button></template
        >
        <template v-else>
          <button
            title="上级目录"
            :disabled="busy || !path"
            @click="run('list', '', path.split('/').slice(0, -1).join('/'))"
          >
            <ArrowUp />
          </button>
          <b>/{{ path }}</b
          ><input placeholder="筛选文件" v-model="filter" />
          <button :disabled="busy" title="刷新" @click="run()">
            <RefreshCw />
          </button>
          <button
            :disabled="busy"
            title="新建文件夹"
            @click="creating = !creating"
          >
            <FolderPlus />
          </button>
          <button
            :disabled="busy"
            title="上传文件"
            @click="enqueue(true, false)"
          >
            <Upload />
          </button>
          <button
            :disabled="busy"
            title="递归上传文件夹"
            @click="enqueue(true, true)"
          >
            <Folder />上传目录
          </button>
        </template>
        <button title="断开" :disabled="!vnc && (busy || pending)" @click="end">
          <Unplug />
        </button>
      </div>
      <div ref="screen" v-if="vnc" class="vnc-screen"></div>
      <template v-else>
        <template v-if="!restored"><div class="remote-bar" v-if="creating">
          <input
            placeholder="文件夹名称"
            v-model="mkdir"
            @keydown.enter="mkdir && run('mkdir', mkdir)"
          /><button :disabled="busy || !mkdir" @click="run('mkdir', mkdir)">
            创建
          </button>
        </div>
        <div class="remote-bar" v-if="remove">
          删除 {{ remove.name }}？<button
            @click="run(remove.dir ? 'rmdir' : 'delete', remove.name)"
          >
            确认删除</button
          ><button @click="remove = undefined">取消</button>
        </div>
        <div class="listing">
          <div v-for="row in visibleRows" :key="String(row.dir) + row.name">
            <button
              :disabled="busy"
              @click="
                row.dir
                  ? run('list', '', [path, row.name].filter(Boolean).join('/'))
                  : enqueue(false, row.dir, row)
              "
            >
              <component :is="row.dir ? Folder : FileText" />{{ row.name }}
            </button>
            <small>{{
              row.dir ? "文件夹" : row.size.toLocaleString() + " B"
            }}</small>
            <button
              :disabled="busy"
              :title="row.dir ? '递归下载目录' : '下载'"
              @click="enqueue(false, row.dir, row)"
            >
              <Download />
            </button>
            <button
              :disabled="busy || pending"
              v-if="!row.dir || !s3"
              title="删除"
              @click="remove = row"
            >
              <Trash2 />
            </button>
          </div>
          <p v-if="!visibleRows.length">
            {{ filter ? "没有匹配的文件" : "空目录" }}
          </p>
        </div>
        </template><div class="transfers" :style="restored?{maxHeight:'100%'}:{}" v-if="tasks.length">
          <div>
            <b>传输队列</b><small>{{persist||restored?"退出应用保留进度，关闭标签取消任务":"关闭标签将取消未完成任务"}}</small
            ><button @click="tasks = tasks.filter((t) => t.state !== '完成')">
              清除完成项
            </button>
          </div>
          <div v-for="t in tasks" :key="t.id">
            <component :is="t.up ? Upload : Download" />
            <span
              >{{ t.label }}<small v-if="t.detail">{{ t.detail }}</small>
              <small v-if="t.tick && t.state !== '完成'"
                >{{ t.tick.name }} · {{ amount(t.tick.offset) }} /
                {{ amount(t.tick.size) }} · 已完成 {{ t.tick.done }}</small
              ></span
            >
            <progress
              v-if="t.tick && t.state !== '完成'"
              :value="t.tick.offset"
              :max="t.tick.size || 1"
            />
            {{ t.state }}
            <button
              v-if="['等待', '传输中'].includes(t.state)"
              @click="control(t, '暂停')"
            >
              暂停
            </button>
            <button
              v-if="!t.controlling && ['失败', '已暂停'].includes(t.state)"
              @click="control(t, '继续')"
            >
              继续
            </button>
            <button v-if="t.state !== '完成'" :disabled="t.controlling" @click="control(t, '取消')">
              取消
            </button>
          </div>
        </div>
      </template>
    </template>
    <p role="status" v-if="busy || msg">{{ busy ? "正在处理…" : msg }}</p>
  </div>
</template>
<style scoped>
.remote {
  display: flex;
  flex-direction: column;
  overflow: auto !important;
  font-size: var(--interface-size);
}
.remote.parked {
  visibility: hidden;
  pointer-events: none;
  z-index: -1;
}
.remote > form {
  margin: auto;
  width: min(390px, 92%);
  padding: 26px;
  box-shadow: none;
  gap: 0;
  max-height: none;
  flex-shrink: 0;
}
.identity,
.line,
.remote-bar,
.listing > div,
.listing button {
  display: flex;
  align-items: center;
  gap: 10px;
}
.identity {
  font-size: 18px;
  letter-spacing: -0.3px;
  margin-bottom: 22px;
}
.identity svg {
  width: 23px;
  height: 23px;
  color: var(--accent);
}
fieldset {
  border: 0;
  margin: 0;
  padding: 0;
  display: grid;
  gap: 14px;
  min-width: 0;
}
form label {
  display: grid;
  gap: 5px;
  flex: 1;
  min-width: 0;
  color: var(--ink);
}
form input,
.remote-bar input:not([type="checkbox"]) {
  padding: 8px 10px;
  border: 1px solid var(--line);
  background: var(--panel);
  border-radius: 8px;
}
form input:focus {
  border-color: var(--accent);
}
.port {
  flex: 0 0 88px;
}
.go {
  background: var(--button);
  color: white;
  padding: 9px;
  border-radius: 8px;
}
.remote-bar {
  padding: 8px 14px;
  border-bottom: 1px solid var(--line);
  flex-wrap: wrap;
}
.remote-bar b,
.listing button:first-child {
  flex: 1;
  overflow-wrap: anywhere;
}
.remote-bar button,
.listing button {
  padding: 5px;
}
.listing {
  flex: 1;
  overflow: auto;
  padding: 8px;
}
.listing > div {
  padding: 3px 6px;
  border-radius: 6px;
  content-visibility: auto;
  contain-intrinsic-height: 34px;
}
.listing > div:hover {
  background: var(--soft);
}
.remote small,
.remote p {
  color: var(--muted);
  font-size: 12px;
}
.remote p {
  text-align: center;
  overflow-wrap: anywhere;
}
.vnc-screen {
  flex: 1;
  min-height: 0;
  overflow: hidden;
}
.transfers {
  border-top: 1px solid var(--line);
  background: var(--panel);
  padding: 6px 14px;
  max-height: 36%;
  overflow: auto;
}
.transfers > div {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 4px 0;
}
.transfers span,
.transfers b {
  flex: 1;
  min-width: 0;
  overflow-wrap: anywhere;
}
.transfers small {
  display: block;
}
.transfers progress {
  width: 18%;
  accent-color: var(--accent);
}
.remote-bar select {
  background: var(--panel);
  padding: 5px;
}
</style>
