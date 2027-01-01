<script setup lang="ts">
import { ref, onMounted, onBeforeUnmount, watch, nextTick } from "vue";
import { Terminal } from "@xterm/xterm";
import Forward from "./Forward.vue";
import type { SearchAddon } from "@xterm/addon-search";
import { Search, X, ChevronUp, ChevronDown } from "lucide-vue-next";
import { FitAddon } from "@xterm/addon-fit";
import "@xterm/xterm/css/xterm.css";
import { invoke, Channel } from "@tauri-apps/api/core";
import { queueOutput } from "./output";
import { interrupt, capture, recording, playing } from "./macros";
import { highlight } from "./highlight";
import { live } from "./sessions";
import { options } from "./appearance";
const emit = defineEmits(["login", "settings", "commands"]);
const props = defineProps<{
  tab: {
    sid: string;
    local?: boolean;
    localProgram?: string;
    x11?: object;
    device?: string;
    baud?: number;
    bits?: number;
    stops?: number;
    flow?: string;
    parity?: string;
    protocol?: string;
    historyLines?: number;
    env?: string;
    startup?: string;
    steps?: object[];
    heartbeat?: number;
    name: string;
    user: string;
    host: string;
    stored: boolean;
    retry: object | null;
  };
  visible: boolean;
  primary?: boolean;
}>();
const box = ref<HTMLElement>(),
  status = ref("连接中"),
  automatic = ref(!!props.tab.retry);
const term = new Terminal({
  ...options.value,

  allowProposedApi: true, // Search decorations in xterm 6
  minimumContrastRatio: 3,
  scrollback: props.tab.historyLines || 5000,
  cursorBlink: false,
});
const fit = new FitAddon();
const chunks: Uint8Array[] = [];
let bytesLogged = 0;
const logger = {
  enabled: false,
  toggle() {
    logger.enabled = !logger.enabled;
  },
  clear() {
    chunks.length = 0;
    bytesLogged = 0;
  },
  read() {
    const data = new Uint8Array(bytesLogged);
    let i = 0;
    for (const c of chunks) {
      data.set(c, i);
      i += c.length;
    }
    return new TextDecoder()
      .decode(data)
      .replace(/\x1b\[[0-?]*[ -/]*[@-~]/g, "");
  },
};

let closed = false,
  ready = false,
  id = props.tab.sid,
  frame = 0,
  timer = 0,
  attempt = 0,
  started = 0;
let previousWidth = 0,
  previousHeight = 0;
function fitVisible() {
  const node = box.value;
  if (!node || closed || !props.visible) return;
  const width = node.clientWidth,
    height = node.clientHeight;
  if (
    !width ||
    !height ||
    (width === previousWidth && height === previousHeight)
  )
    return;
  fit.fit();
  previousWidth = width;
  previousHeight = height;
}
let settle = 0,
  lastFit = 0;
function scheduleFit() {
  if (frame || closed || !props.visible) return;
  frame = requestAnimationFrame(() => {
    frame = 0;
    clearTimeout(settle);
    const fitNow = () => {
      fitVisible();
      lastFit = performance.now();
    };
    if (
      (!previousWidth && !lastFit) ||
      (document.documentElement.classList.contains("sizing") &&
        performance.now() - lastFit > 200)
    )
      fitNow();
    else settle = window.setTimeout(fitNow, 80);
  });
}
let dirty = false;
let appliedLook = JSON.stringify(options.value);
function applyLook() {
  if (!dirty || closed) return;
  dirty = false;
  const next = JSON.stringify(options.value);
  if (next === appliedLook) return;
  appliedLook = next;
  previousWidth = 0;
  term.options = options.value;
  fitVisible();
}
watch(options, () => {
  dirty = true;
  // A hidden WebView pane cannot measure the new font until it is shown.
  if (props.visible) applyLook();
});
let screenWidth = 0, screenHeight = 0;
const observer = new ResizeObserver((entries) => {
  // Font or display scale can change the cells without resizing their parent.
  if (closed || !props.visible) return;
  for (const entry of entries) {
    if (entry.target === box.value || !entry.contentRect.height) continue;
    const { width, height } = entry.contentRect;
    if (width !== screenWidth || height !== screenHeight) {
      screenWidth = width;
      screenHeight = height;
      previousWidth = 0;
    }
  }
  scheduleFit();
});
watch(
  () => [props.visible, props.primary],
  async ([visible]) => {
    if (!visible) clearTimeout(settle);
    if (!visible && finding.value) {
      clearTimeout(debounce);
      search?.clearDecorations();
    }
    if (visible) {
      await nextTick();
      if (closed || !props.visible) return;
      if (!previousWidth && !lastFit) lastFit = performance.now();
      applyLook();
      if (finding.value && query.value) find(false, true);
      scheduleFit();
      if (!closed && props.primary) term.focus();
    }
  },
);
function send(args: object, session = id, strict = false) {
  if (!closed && id === session)
    return invoke("control", { id: session, close: false, ...args }).catch(
      (e) => {
        if (!closed && id === session && ready) status.value = String(e);
        if (strict) throw e;
      },
    );
}
// Only one input IPC is outstanding. Scope the buffer to the current transport.
let buffer = "",
  sending = "";
async function input(data: string, strict = false) {
  if (!ready || closed) return;
  const current = id;
  if (buffer.length + data.length > 4 * 1024 * 1024) {
    status.value = "输入缓冲已满，未发送此次输入";
    return;
  }
  if (!strict && recording.value === props.tab.sid)
    capture(props.tab.sid, data);
  if (!strict && playing.value === props.tab.sid) interrupt(props.tab.sid);
  buffer += data;
  if (sending === current) return;
  sending = current;
  try {
    while (ready && !closed && id === current && buffer.length) {
      let cut = Math.min(buffer.length, 16384);
      if (cut < buffer.length && /[\uD800-\uDBFF]/.test(buffer[cut - 1])) cut--;
      const part = buffer.slice(0, cut);
      buffer = buffer.slice(cut);
      await send({ data: part }, current, strict);
      strict = false;
    }
  } catch (e) {
    if (current === id) buffer = "";
    throw e;
  } finally {
    if (sending === current) sending = "";
  }
}
async function connect(retry: boolean) {
  if (closed) return;
  if (retry) {
    if (!automatic.value) {
      status.value = "重连已关闭";
      return;
    }
    id = crypto.randomUUID();
    status.value = "重新连接中";
  }
  const current = id;
  const initialSize = [term.cols, term.rows];
  const out = new Channel<ArrayBuffer>();
  out.onmessage = (bytes) => {
    if (closed || current !== id) return;
    if (!ready) {
      ready = true;
      // The pane can be resized while the PTY is opening.
      if (initialSize[0] !== term.cols || initialSize[1] !== term.rows)
        void send({ size: [term.cols, term.rows] }, current);
      live.set(props.tab.sid, {
        logger,
        search: showSearch,
        name: props.tab.local
          ? props.tab.name
          : props.tab.name + " · " + props.tab.user + "@" + props.tab.host,
        focus: () => term.focus(),
        write: async (data) => {
          if (
            !ready ||
            closed ||
            current !== id ||
            sending ||
            buffer.length ||
            data.length > 16384
          )
            throw Error("会话忙");
          await input(data, true);
        },
      });
      started = Date.now();
      status.value = "已连接";
      if (retry) {
        term.reset();
        term.writeln("已建立新会话，未重放旧命令。");
      }
    }
    if (logger.enabled && bytes.byteLength) {
      chunks.push(new Uint8Array(bytes).slice());
      bytesLogged += bytes.byteLength;
      while (bytesLogged > 262144 || chunks.length > 4096)
        bytesLogged -= chunks.shift()!.length;
    }
    queueOutput((done) => {
      if (closed || current !== id) return done();
      term.write(new Uint8Array(bytes), () => {
        done();
        send({}, current);
      });
    });
  };
  let failure = "";
  try {
    await invoke(props.tab.local ? "local_terminal" : "connect", {
      id,
      out,
      x11: props.tab.x11,
      program: props.tab.protocol === "本地终端" ? props.tab.localProgram : null,
      line:
        props.tab.protocol === "串口"
          ? {
              bits: props.tab.bits,
              stops: props.tab.stops,
              parity: props.tab.parity,
              flow: props.tab.flow,
            }
          : null,
      serial:
        props.tab.protocol === "串口"
          ? [props.tab.device, props.tab.baud]
          : null,
      preferences: {
        heartbeat: props.tab.heartbeat,
        env: props.tab.env || "",
        steps: retry ? [] : props.tab.steps || [],
        startup: retry ? "" : props.tab.startup || "",
      },
      size: initialSize,
      retry: retry ? props.tab.retry : null,
      stored: props.tab.stored,
    });
  } catch (e) {
    failure = String(e);
  }
  if (closed) return;
  if (ready && Date.now() - started > 60000) attempt = 0;
  interrupt(props.tab.sid);
  live.delete(props.tab.sid);
  ready = false;
  buffer = "";
  // Preserve output order without making the retry timer wait for painting.
  const finishLine = (text: string) =>
    queueOutput((done) => {
      if (closed || current !== id) return done();
      term.writeln(text, done);
    });
  if (failure) finishLine("\r\n" + failure);
  if (
    failure &&
    automatic.value &&
    props.tab.retry &&
    attempt < 3 &&
    !failure.includes("停止重连")
  ) {
    const seconds = 2 ** ++attempt;
    status.value = seconds + " 秒后重连 · " + attempt + "/3";
    timer = window.setTimeout(() => connect(true), seconds * 1000);
  } else {
    status.value = "连接已关闭";
    finishLine(
      props.tab.local
        ? props.tab.x11
          ? "\r\nX11 会话已退出。"
          : "\r\n本地终端已退出。"
        : "\r\n连接已关闭。需要新凭据时，请从主机栏重新登录。",
    );
  }
}
const finding = ref(false),
  query = ref(""),
  sensitive = ref(false),
  matches = ref(""),
  field = ref<HTMLInputElement>();
let search: SearchAddon | undefined,
  debounce = 0;
let loading = false;
async function showSearch() {
  if (loading) return;
  if (!search) {
    loading = true;
    try {
      const { SearchAddon } = await import("@xterm/addon-search");
      if (closed) return;
      search = new SearchAddon({ highlightLimit: 500 });
    } finally {
      loading = false;
    }
    term.loadAddon(search!);
    search!.onDidChangeResults(
      ({ resultIndex, resultCount }) =>
        (matches.value =
          resultIndex < 0
            ? resultCount
              ? "500+"
              : "无匹配"
            : resultIndex + 1 + " / " + resultCount),
    );
  }
  finding.value = true;
  nextTick(() => {
    field.value?.focus();
    field.value?.select();
    if (query.value) find();
  });
}
function find(back = false, incremental = false) {
  clearTimeout(debounce);
  if (!query.value) {
    search?.clearDecorations();
    term.clearSelection();
    matches.value = "";
    return;
  }
  const opts = {
    caseSensitive: sensitive.value,
    incremental,
    decorations: {
      matchOverviewRuler: "#d49b42",
      matchBorder: "#d49b42",
      activeMatchColorOverviewRuler: "#3893f4",
      activeMatchBorder: "#3893f4",
    },
  };
  const ok = back
    ? search?.findPrevious(query.value, opts)
    : search?.findNext(query.value, opts);
  if (!ok) matches.value = "无匹配";
}
watch([query, sensitive], () => {
  clearTimeout(debounce);
  debounce = window.setTimeout(() => find(false, true), 130);
});
function hideSearch() {
  clearTimeout(debounce);
  finding.value = false;
  search?.clearDecorations();
  term.clearSelection();
  term.focus();
}
function key(e: KeyboardEvent) {
  if (
    e.type === "keydown" &&
    !e.isComposing &&
    e.keyCode !== 229 &&
    !e.altKey &&
    (e.metaKey || (e.ctrlKey && e.shiftKey)) &&
    (e.code === "KeyF" || e.key.toLowerCase() === "f")
  ) {
    e.preventDefault();
    e.stopPropagation();
    if (!e.repeat) showSearch();
    return false;
  }
  if (e.isComposing || e.keyCode === 229 || !ready || e.type !== "keydown")
    return true;
  if (
    (e.key === "Tab" || e.code === "Tab") &&
    e.shiftKey &&
    !e.ctrlKey &&
    !e.altKey &&
    !e.metaKey
  ) {
    e.preventDefault();
    e.stopPropagation();
    void input("\x1b[Z");
    return false;
  }
  if (e.ctrlKey && e.shiftKey && !e.altKey && !e.metaKey) {
    const k =
      e.code === "KeyC" ? "c" : e.code === "KeyV" ? "v" : e.key.toLowerCase();
    if (k === "c" || k === "v") {
      e.preventDefault();
      e.stopPropagation();
      if (e.repeat) return false;
      if (!navigator.clipboard) {
        status.value = "剪贴板不可用";
        return false;
      }
    }
    if (k === "c") {
      if (!term.hasSelection()) return false;
      e.preventDefault();
      navigator.clipboard
        .writeText(term.getSelection())
        .catch(() => (status.value = "无法写入剪贴板"));
      return false;
    }
    if (k === "v") {
      e.preventDefault();
      const current = id;
      navigator.clipboard
        .readText()
        .then((text) => {
          if (!closed && ready && current === id) term.paste(text);
        })
        .catch(() => (status.value = "请使用系统粘贴"));
      return false;
    }
  }
  return true;
}
import { showMenu } from "./menu";
import {
  Copy,
  Clipboard,
  TextSelect,
  Eraser,
  Zap,
  Settings2,
} from "lucide-vue-next";
function context(e: MouseEvent) {
  const selection = term.getSelection();
  const focus = () => term.focus();
  showMenu(
    e,
    [
      {
        label: "复制选区",
        icon: Copy,
        hint: "Ctrl ⇧ C",
        disabled: !selection,
        run: () => {
          focus();
          void clipboard(true, selection);
        },
      },
      {
        label: "粘贴",
        icon: Clipboard,
        hint: "Ctrl ⇧ V",
        run: () => {
          focus();
          void clipboard(false);
        },
      },
      {
        label: "全选",
        icon: TextSelect,
        run: () => {
          focus();
          term.selectAll();
        },
      },
      {
        label: "搜索终端",
        icon: Search,
        hint: /Mac/.test(navigator.platform) ? "⌘ F" : "Ctrl ⇧ F",
        separator: true,
        run: showSearch,
      },
      {
        label: "清除滚动历史",
        icon: Eraser,
        run: () => {
          term.clear();
          focus();
        },
      },
      ...(props.primary
        ? [{ label: "快捷命令", icon: Zap, run: () => emit("commands") }]
        : []),
      {
        label: "主题与字体",
        icon: Settings2,
        separator: true,
        run: () => emit("settings"),
      },
    ],
    focus,
  );
}
async function clipboard(copy: boolean, selection = "") {
  const current = id;
  try {
    if (copy && selection) await navigator.clipboard.writeText(selection);
    else if (!copy) {
      const data = await navigator.clipboard.readText();
      if (current === id && ready && !closed) term.paste(data);
    }
  } catch {
    status.value = "剪贴板不可用";
  }
}
let clearHighlights = () => {};
onMounted(() => {
  term.loadAddon(fit);
  term.open(box.value!);
  clearHighlights = highlight(term, () => props.visible);
  fitVisible();
  if (props.primary) term.focus();
  observer.observe(box.value!);
  const screen = box.value!.querySelector(".xterm-screen");
  if (screen) observer.observe(screen);
  term.onData((data) => {
    if (ready) void input(data);
  });
  term.onResize(({ cols, rows }) => {
    if (ready) send({ size: [cols, rows] });
  });
  term.attachCustomKeyEventHandler(key);
  void connect(false);
});
onBeforeUnmount(() => {
  interrupt(props.tab.sid);
  live.delete(props.tab.sid);
  clearTimeout(debounce);
  clearTimeout(timer);
  clearTimeout(settle);
  cancelAnimationFrame(frame);
  send({ close: true });
  closed = true;
  observer.disconnect();
  logger.clear();
  clearHighlights();
  term.dispose();
});
</script>
<template>
  <div class="terminal">
    <div class="bar">
      <span :class="{ online: status === '已连接' }"
        >{{ tab.local ? tab.name : tab.user + "@" + tab.host }} ·
        {{ status }}</span
      ><button
        v-if="
          !tab.local && (status === '连接已关闭' || status === '重连已关闭')
        "
        @click="emit('login')"
      >
        重新登录</button
      ><button title="搜索终端" @click="showSearch"><Search /></button>
      <Forward v-if="!tab.local" :tab="tab" />
      <label v-if="tab.retry"
        ><input type="checkbox" v-model="automatic" />自动重连</label
      >
    </div>
    <div v-if="finding" class="findbar" @keydown.esc="hideSearch">
      <input
        ref="field"
        v-model="query"
        maxlength="256"
        placeholder="搜索终端输出"
        @keydown.enter="!$event.isComposing && find($event.shiftKey)"
      />
      <small>{{ matches }}</small><button
        title="区分大小写"
        :class="{ on: sensitive }"
        @click="sensitive = !sensitive"
      >
        Aa
      </button>
      <button title="上一处" @click="find(true)"><ChevronUp /></button
      ><button title="下一处" @click="find()"><ChevronDown /></button
      ><button title="关闭搜索" @click="hideSearch"><X /></button>
    </div>
    <div
      class="shell"
      :style="{ background: options.theme.background }"
      @contextmenu.prevent="context"
    >
      <div ref="box" class="terminal-grid"></div>
    </div>
  </div>
</template>
<style scoped>
/* FitAddon measures its direct parent. Leave the shell padding outside it. */
.terminal-grid {
  width: 100%;
  height: 100%;
}
.terminal {
  container-type: inline-size;
  flex: 1;
  display: flex;
  flex-direction: column;
  min-height: 0;
  overflow: hidden;
}
.bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  font-size: 12px;
  padding: 0 12px;
  min-height: 32px;
  background: var(--panel);
  border-bottom: 1px solid var(--line);
  color: var(--muted);
}
.bar span:before {
  display: inline-block;
  content: "";
  height: 6px;
  width: 6px;
  border-radius: 50%;
  background: var(--muted);
  margin: 0 8px 1px 0;
}
.bar .online:before {
  background: var(--mint);
}
.bar span {
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}
label {
  font-size: 11px;
  white-space: nowrap;
}
input {
  width: auto;
  accent-color: var(--accent);
  margin: 0 5px;
  vertical-align: middle;
}
.findbar {
  display: flex;
  align-items: center;
  gap: 3px;
  padding: 4px 8px;
  background: var(--panel);
  border-bottom: 1px solid var(--line);
}
.findbar input {
  flex: 1 1 0;
  min-width: 0;
}
.findbar button, .bar button {
  flex: none;
}
.findbar small {
  white-space: nowrap;
}
.findbar .on {
  color: var(--accent);
  background: var(--tint);
}
.bar > span {
  margin-right: auto;
}
.bar > button,
.findbar button {
  padding: 4px;
}
@container (max-width: 255px) {
  .bar, .findbar { padding-inline: 4px; gap: 2px; }
  .findbar small { display: none; }
  .findbar button, .bar > button { padding: 2px; }
}
@container (max-width: 165px) {
  .findbar { flex-wrap: wrap; }
  .findbar input { flex-basis: 100%; }
  .bar > span { display: none; }
}
@container (max-width:335px) {
  .bar > label {
    display: none;
  }
}
</style>
