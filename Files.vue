<script setup lang="ts">
import { pending, checkpoint, type RecordData } from "./queue";
import {
  computed,
  watch,
  markRaw,
  reactive,
  ref,
  onMounted,
  onBeforeUnmount,
} from "vue";
import { invoke, Channel } from "@tauri-apps/api/core";
import {
  Bookmark,
  Star,
  Maximize2,
  Monitor,
  Server,
  ArrowDownUp,
  HardDrive,
  ChevronsUpDown,
  Folder,
  FileText,
  ArrowUp,
  RefreshCw,
  ArrowRight,
  ArrowLeft,
  MoreHorizontal,
  FolderPlus,
  Pause,
  Play,
  X,
} from "lucide-vue-next";
import { showMenu } from "./menu";
import {
  Download,
  Upload,
  Pencil,
  Trash2,
  LockKeyhole,
  FilePenLine,
} from "lucide-vue-next";
const showLocal = ref(false);
const emit = defineEmits(["login", "expand", "undock", "close-warning"]);
const props = defineProps<{
  compact?: boolean;
  tab: {
    sid: string;
    remoteDir?: string;
    owner: string;
    retry: object | null;
    stored: boolean;
    user: string;
    host: string;
    port: number;
  };
  visible: boolean;
}>();

const id = props.tab.sid,
  owner = props.tab.owner;
const warning = ref(""),
  network = ref(""),
  offline = ref(false),
  limit = ref(100);
let paint = 0,
  target = false,
  rewind = false;
let heartbeat = 0,
  backoff = 0,
  wake: (() => void) | undefined,
  repair: Promise<boolean> | undefined;
const automatic = ref(Boolean(props.tab.retry));
function wait(ms: number) {
  return new Promise<void>((resolve) => {
    wake = resolve;
    backoff = window.setTimeout(resolve, ms);
  });
}
async function failed() {
  if (closed) return false;
  if (offline.value || repair) return true;
  try {
    return (await invoke<boolean>("sftp_check", { id })) === false;
  } catch {
    return true;
  }
}
function recover() {
  if (repair) return repair;
  repair = reopen().finally(() => {
    repair = undefined;
  });
  return repair;
}
async function reopen() {
  offline.value = true;
  if (!automatic.value || !props.tab.retry) {
    network.value = "连接断开，请重新登录";
    return false;
  }
  for (const seconds of [2, 4, 8]) {
    network.value = seconds + " 秒后重连";
    await wait(seconds * 1000);
    if (closed || !automatic.value) {
      network.value = "已停止重连";
      return false;
    }
    try {
      await invoke("sftp_reconnect", {
        id,
        profile: props.tab.retry,
        stored: props.tab.stored,
      });
      offline.value = false;
      network.value = "";
      return true;
    } catch (e) {
      network.value = String(e);
      if (network.value.includes("停止重连")) break;
    }
  }
  return false;
}
async function reconnect() {
  if (repair || closed) return;
  if ((await recover()) && !closed) {
    void load(panes[1], panes[1].path || ".", false);
    void pump();
  }
}

type Listing = {
  path: string;
  parent: string;
  items: [string, boolean, number, number | null][];
};
const panes = reactive(
  [false, true].map((remote) => ({
    remote,
    path: "",
    parent: "",
    items: [] as Listing["items"],
    busy: false,
    error: "",
    address: "",
    filter: "",
    limit: 150,
    sort: "default",
    descending: false,
  })),
);
type Pane = (typeof panes)[number];
const bookmarks = ref<string[][]>(
  JSON.parse(localStorage.getItem("bookmarks:" + owner) || "[[],[]]"),
);
function marks(e: MouseEvent, p: Pane) {
  const paths = bookmarks.value[p.remote ? 1 : 0];
  const current = p.path;
  const marked = paths.includes(current);
  showMenu(e, [
    {
      label: marked ? "移除当前书签" : "收藏当前目录",
      icon: Star,
      disabled: !current || p.busy,
      run: () => {
        if (marked) paths.splice(paths.indexOf(current), 1);
        else paths.unshift(current);
        localStorage.setItem(
          "bookmarks:" + owner,
          JSON.stringify(bookmarks.value),
        );
      },
    },
    ...paths.map((path) => ({
      label: path,
      icon: Bookmark,
      disabled: p.busy,
      run: () => load(p, path),
    })),
  ]);
}
function sort(p: Pane, by: string) {
  p.descending = p.sort === by ? !p.descending : false;
  p.sort = by;
}
const collator = new Intl.Collator(undefined, { numeric: true });
function listing(p: Pane) {
  const needle = p.filter.toLowerCase();
  const items = needle
    ? p.items.filter(([name]) => name.toLowerCase().includes(needle))
    : p.items;
  if (p.sort === "default") return items;
  const sign = p.descending ? -1 : 1;
  return [...items].sort(
    (a, b) =>
      Number(b[1]) - Number(a[1]) ||
      sign * (p.sort === "size" ? a[2] - b[2] : collator.compare(a[0], b[0])),
  );
}
const localItems = computed(() => listing(panes[0])),
  remoteItems = computed(() => listing(panes[1]));
type Task = {
  uid: string;
  external: RecordData["external"];
  missing?: boolean;
  key: string;
  name: string;
  local: string;
  remote: string;
  upload: boolean;
  file?: File;
  entry?: FileSystemEntry;
  resume: boolean;
  stopping?: Promise<void>;
  status: string;
  done: number;
  total: number;
  finished: boolean;
};
const tasks = ref<Task[]>([]),
  status = ref("正在连接 SFTP…"),
  over = ref(false);
let closed = false,
  running = false,
  dragName = "";
const unfinished = computed(
  () => tasks.value.filter((t) => !t.finished).length,
);
const detached = new Map<string, Task>();
function attachmentKey(
  remote: string,
  name: string,
  kind: string | null,
  total: number,
) {
  return JSON.stringify([remote, name, kind, kind === "folder" ? 0 : total]);
}
function save(t: Task, phase?: RecordData["phase"]) {
  if (!owner) return Promise.resolve();
  const { uid, name, local, remote, total, resume, upload, external } = t;
  return checkpoint(
    uid,
    phase
      ? {
          uid,
          owner,
          name,
          local,
          remote,
          total,
          resume,
          upload,
          external,
          phase,
        }
      : undefined,
  ).catch((e) => {
    warning.value = "无法保存传输队列：" + String(e);
    throw e;
  });
}
function keep(t: Task, phase?: RecordData["phase"]) {
  void save(t, phase).catch(() => {});
}
async function restoreQueue() {
  if (!owner) return;
  try {
    for (const job of await pending(owner)) {
      const missing = Boolean(job.external);
      const finished =
        missing || job.phase === "paused" || job.phase === "failed";
      tasks.value.push({
        ...job,
        missing,
        finished,
        done: 0,
        key: id + ":" + crypto.randomUUID(),
        resume: job.resume || job.phase !== "waiting",
        status: missing
          ? "请在原目录重新拖入"
          : job.phase === "paused"
            ? "已暂停"
            : job.phase === "failed"
              ? "待检查"
              : "等待",
      });
      if (missing)
        detached.set(
          attachmentKey(job.remote, job.name, job.external, job.total),
          tasks.value.at(-1)!,
        );
    }
  } catch (e) {
    warning.value = "队列读取失败：" + String(e);
  }
}
async function load(p: Pane, dir = p.path, mayRetry = true, refresh = false) {
  if (p.busy || closed) return;
  const editing = refresh && p.address !== p.path;
  p.busy = true;
  p.error = "";
  const browse = () => invoke<Listing>("browse", { id, remote: p.remote, dir });
  try {
    let result: Listing;
    try {
      result = await browse();
    } catch (e) {
      if (
        !mayRetry ||
        !p.remote ||
        !(await failed()) ||
        !(await recover()) ||
        closed
      )
        throw e;
      result = await browse();
    }
    if (closed) return;
    if (result.path !== p.path) p.filter = "";
    Object.assign(p, result, {
      items: markRaw(result.items),
      address: editing ? p.address : result.path,
      limit: refresh ? p.limit : 150,
    });
    if (owner)
      try {
        localStorage.setItem(
          "dirs:" + owner,
          JSON.stringify(panes.map((x) => x.path)),
        );
      } catch {}
  } catch (e) {
    p.error = String(e);
    if (!editing) p.address = p.path;
  } finally {
    p.busy = false;
  }
}
onMounted(async () => {
  try {
    await invoke("sftp_login", { id });
    if (closed) {
      await invoke("stop_files", { id });
      return;
    }
    await restoreQueue();
    if (closed) return;
    status.value = "";
    let dirs: string[] = [];
    try {
      if (owner)
        dirs = JSON.parse(localStorage.getItem("dirs:" + owner) || "[]");
    } catch {}
    async function initial(p: Pane, remembered: string, configured = "") {
      const home = p.remote ? "." : "";
      await load(p, configured || remembered || home);
      // A removed directory from the last session must not leave a blank pane.
      // Never redirect an explicitly configured destination.
      if (!closed && !configured && remembered && remembered !== home &&
          !p.path && !(p.remote && offline.value)) {
        const error = p.error;
        await load(p, home, false);
        if (p.path) p.error = "上次目录不可用，已返回主目录：" + error;
      }
    }
    await Promise.all([
      initial(panes[0], dirs?.[0]),
      initial(panes[1], dirs?.[1], props.tab.remoteDir),
    ]);
    if (closed) return;
    if (!offline.value) void pump();
    let checking = false;
    heartbeat = window.setInterval(async () => {
      if (checking || running || repair || offline.value || closed) return;
      checking = true;
      try {
        if ((await failed()) && !closed) await reconnect();
      } finally {
        checking = false;
      }
    }, 30000);
  } catch (e) {
    status.value = String(e);
  }
});
onBeforeUnmount(() => {
  releaseCopy();
  closed = true;
  cancelAnimationFrame(paint);
  clearInterval(heartbeat);
  clearTimeout(backoff);
  wake?.();
  invoke("stop_files", { id });
});
function clearHistory() {
  detached.clear();
  for (const t of tasks.value)
    if (t.finished && !["已取消", "已完成"].includes(t.status)) keep(t);
  tasks.value = tasks.value.filter((t) => !t.finished);
}
function enqueue(
  name: string,
  upload: boolean,
  total: number,
  file?: File,
  entry?: FileSystemEntry,
) {
  const [local, remote] = panes;
  if (!remote.path || remote.busy || (!file && (!local.path || local.busy))) {
    remote.error = "请等待目录加载完成后重新传输";
    return;
  }
  const external = entry ? "folder" : file ? "file" : null;
  if (external) {
    const key = attachmentKey(remote.path, name, external, total);
    const old = detached.get(key);
    if (old) {
      detached.delete(key);
      old.missing = false;
      old.file = file;
      old.entry = entry ? markRaw(entry) : undefined;
      retry(old);
      return;
    }
  }
  tasks.value.push({
    uid: crypto.randomUUID(),
    external,
    name,
    upload,
    file,
    entry: entry ? markRaw(entry) : undefined,
    resume: resumeMode.value,
    local: local.path,
    remote: remote.path,
    key: id + ":" + crypto.randomUUID(),
    status: "等待",
    done: 0,
    total,
    finished: false,
  });
  keep(tasks.value.at(-1)!, "waiting");
  void pump();
}
const resumeMode = ref(localStorage.resumeDefault === "true");
const editor = ref(false),
  text = ref(""),
  original = ref(""),
  editorPath = ref(""),
  discard = ref(false);
const external = ref(false);
const originalText = computed(() => original.value.replace(/\r\n/g, "\n"));
const unsaved = computed(() => editor.value && (
  external.value || changing.value || text.value !== originalText.value
));
watch([unsaved, unfinished], ([dirty, count]) => {
  emit("close-warning", [
    dirty ? "关闭后将丢弃未保存的远程编辑和外部编辑副本。" : "",
    count ? "仍有 " + count + " 个传输任务，关闭后将中断传输。" : "",
  ].join(""));
});
const editId = crypto.randomUUID();
let disposed = false;
onBeforeUnmount(() => (disposed = true));
function releaseCopy() {
  if (external.value)
    void invoke("external_edit", { id: editId, action: "close" }).catch(
      () => {},
    );
  external.value = false;
}
async function externalEdit() {
  if (changing.value) return;
  changing.value = true;
  failure.value = "";
  try {
    const read = external.value;
    const result = await invoke<string>("external_edit", {
      id: editId,
      action: read ? "read" : "open",
      text: read ? null : text.value,
    });
    external.value = true;
    if (disposed) {
      releaseCopy();
      return;
    }
    if (read) {
      text.value = result.replace(/\r\n/g, "\n");
      releaseCopy();
    }
  } catch (e) {
    failure.value = String(e);
  } finally {
    changing.value = false;
  }
}
function closeEditor() {
  if (external.value && !discard.value) {
    discard.value = true;
    return;
  }
  if (changing.value) return;
  if (text.value !== originalText.value && !discard.value) {
    discard.value = true;
    return;
  }
  releaseCopy();
  editor.value = false;
  discard.value = false;
  text.value = "";
  original.value = "";
  failure.value = "";
}
async function editText(save: boolean) {
  if (external.value || changing.value || discard.value) return;
  if (!save) editorPath.value = panes[1].path;
  changing.value = true;
  failure.value = "";
  try {
    const body =
      text.value === originalText.value
        ? original.value
        : original.value.includes("\r\n")
          ? text.value.replace(/\r?\n/g, "\r\n")
          : text.value;
    const content = await invoke<string>("edit_remote", {
      id,
      dir: editorPath.value,
      name: selected.value,
      ...(save ? { original: original.value, content: body } : {}),
    });
    original.value = content;
    text.value = originalText.value;
    action.value = "";
    editor.value = true;
    if (save) {
      closeAfterSave();
      void load(panes[1]);
    }
  } catch (e) {
    failure.value = String(e);
  } finally {
    changing.value = false;
  }
}
function closeAfterSave() {
  releaseCopy();
  editor.value = false;
  discard.value = false;
  text.value = "";
  original.value = "";
}
const action = ref(""),
  selected = ref(""),
  value = ref(""),
  changing = ref(false),
  failure = ref(""),
  perm = ref("");
const labels: Record<string, string> = {
  mkdir: "新建目录",
  rename: "重命名",
  chmod: "修改权限",
  delete: "永久删除",
  choose: "远端操作",
};
function fileMenu(
  e: MouseEvent,
  p: Pane,
  name: string,
  dir: boolean,
  size: number,
  mode: number | null,
) {
  if (p.busy) return;
  const path = p.path;
  function here(fn: () => unknown) {
    return () => {
      if (p.path === path && !closed && !p.busy) fn();
    };
  }
  showMenu(e, [
    {
      label: p.remote ? "下载" : "上传",
      icon: p.remote ? Download : Upload,
      disabled: panes.some((x) => x.busy || !x.path),
      run: here(() => enqueue(name, !p.remote, size)),
    },
    ...(dir
      ? [
          {
            label: "打开文件夹",
            icon: Folder,
            run: here(() => load(p, path.replace(/[\\/]$/, "") + "/" + name)),
          },
        ]
      : []),
    ...(p.remote
      ? [
          ...(!dir
            ? [
                {
                  label: "编辑文本",
                  icon: FilePenLine,
                  run: here(() => {
                    dialog("choose", name, mode);
                    void editText(false);
                  }),
                },
              ]
            : []),
          {
            label: "重命名",
            icon: Pencil,
            separator: true,
            run: here(() => dialog("rename", name, mode)),
          },
          {
            label: "修改权限",
            icon: LockKeyhole,
            run: here(() => dialog("chmod", name, mode)),
          },
          {
            label: "永久删除…",
            icon: Trash2,
            separator: true,
            danger: true,
            run: here(() => dialog("delete", name, mode)),
          },
        ]
      : []),
  ]);
}
function dialog(op: string, name = "", mode: number | null = null) {
  action.value = op;
  selected.value = name;
  failure.value = "";
  perm.value = mode == null ? "" : mode.toString(8).padStart(3, "0");
  value.value = op === "rename" ? name : op === "chmod" ? perm.value : "";
}
async function change() {
  if (changing.value || action.value === "choose") return;
  changing.value = true;
  const p = panes[1];
  try {
    await invoke("manage", {
      id,
      dir: p.path,
      name: action.value === "mkdir" ? value.value : selected.value,
      op: action.value,
      value: value.value,
    });
    action.value = "";
    await load(p);
  } catch (e) {
    failure.value = String(e);
    if (await failed()) void reconnect();
  } finally {
    changing.value = false;
  }
}
async function cancel(t: Task, pause = false) {
  if (t.finished || t.stopping) return;
  if (t.status === "等待" || t.status === "等待重连") {
    keep(t);
    t.status = "已取消";
    t.finished = true;
    t.file = undefined;
    t.entry = undefined;
    return;
  }
  if (t.status !== "传输中") return;
  const key = t.key;
  t.status = pause ? "暂停中" : "取消中";
  t.stopping = invoke("stop_files", { id, key, pause });
  try {
    await t.stopping;
    if (!closed && !t.finished && t.key === key) keep(t, pause ? "paused" : undefined);
  } catch (error) {
    if (!closed && !t.finished && t.key === key) {
      t.status = "传输中";
      warning.value = (pause ? "暂停" : "取消") + "失败：" + String(error);
    }
  } finally {
    if (t.key === key) t.stopping = undefined;
  }
}
function retry(t: Task) {
  t.stopping = undefined;
  rewind = true;
  t.key = id + ":" + crypto.randomUUID();
  t.resume = true;
  t.finished = false;
  t.status = "等待";
  t.done = 0;
  keep(t, "waiting");
  if (offline.value) void reconnect();
  else void pump();
}
function check(t: Task) {
  if (closed || t.status !== "传输中")
    throw t.status === "暂停中" ? "已暂停" : "已取消";
}
async function transfer(t: Task, remote: string, name: string, file?: File) {
  check(t);
  const { key, local, upload, resume } = t;
  let lastUpdate = -Infinity,
    readError = "";
  const progress = new Channel<[number, number, boolean]>();
  progress.onmessage = async ([done, total, next]) => {
    if (closed || t.finished || t.key !== key) return;
    if (!next || performance.now() - lastUpdate >= 80) {
      t.done = done;
      t.total = total;
      lastUpdate = performance.now();
    }
    if (next && file) {
      try {
        if (t.stopping) await t.stopping.catch(() => {});
        if (closed || t.finished || t.key !== key || t.status !== "传输中") return;
        const data = await file.slice(done, done + 262144).arrayBuffer();
        if (t.stopping) await t.stopping.catch(() => {});
        if (!closed && t.status === "传输中" && t.key === key)
          await invoke("chunk", data, { headers: { "x-job": key } });
      } catch (e) {
        if (closed || t.finished || t.key !== key || t.status !== "传输中")
          return;
        readError = String(e);
        await invoke("stop_files", { id, key, pause: true });
      }
    }
  };
  try {
    await invoke("transfer", {
      id,
      key,
      local,
      remote,
      name,
      upload,
      resume,
      external: file?.size ?? null,
      progress,
    });
  } catch (e) {
    throw readError || e;
  }
}
async function walkDrop(t: Task, entry: FileSystemEntry, parent: string) {
  check(t);
  if (entry.isFile) {
    const file = await new Promise<File>((ok, fail) =>
      (entry as FileSystemFileEntry).file(ok, fail),
    );
    return transfer(t, parent, entry.name, file);
  }
  await invoke("manage", {
    id,
    dir: parent,
    name: entry.name,
    op: t.resume ? "merge" : "mkdir",
    value: "",
  });
  const reader = (entry as FileSystemDirectoryEntry).createReader();
  const path = parent.replace(/\/$/, "") + "/" + entry.name;
  while (true) {
    check(t);
    const batch = await new Promise<FileSystemEntry[]>((ok, fail) =>
      reader.readEntries(ok, fail),
    );
    if (!batch.length) return;
    for (const child of batch) await walkDrop(t, child, path);
  }
}
async function execute(t: Task) {
  for (let round = 0; round <= 3; round++) {
    if (closed || t.finished) return;
    t.status = "传输中";
    await save(t, "started").catch(() => {});
    if (t.stopping) await t.stopping.catch(() => {});
    check(t);
    try {
      if (t.entry) await walkDrop(t, t.entry, t.remote);
      else await transfer(t, t.remote, t.name, t.file);
      return;
    } catch (e) {
      if (closed || t.status !== "传输中" || !(await failed())) throw e;
      check(t);
      t.resume = true;
      t.status = "等待重连";
      if (round === 3) {
        offline.value = true;
        network.value = "连接反复中断";
        return;
      }
      if (!(await recover()) || closed || t.finished) return;
      t.key = id + ":" + crypto.randomUUID();
    }
  }
}
async function pump() {
  if (
    running ||
    closed ||
    offline.value ||
    !tasks.value.some((t) => t.status === "等待")
  )
    return;
  running = true;
  try {
    let cursor = 0;
    while (!closed && !offline.value) {
      if (rewind) {
        cursor = 0;
        rewind = false;
      }
      while (
        cursor < tasks.value.length &&
        tasks.value[cursor].status !== "等待"
      )
        cursor++;
      const t = tasks.value[cursor];
      if (!t) break;
      try {
        await execute(t);
        if (closed) break;
        if (t.finished) continue;
        if (t.status === "等待重连") {
          t.status = "等待";
          break;
        }
        t.status = "已完成";
        t.done = t.total;
      } catch (e) {
        if (closed) break;
        t.status =
          t.status === "取消中"
            ? "已取消"
            : t.status === "暂停中"
              ? "已暂停"
              : String(e);
      }
      t.finished = true;
      if (["已完成", "已取消"].includes(t.status)) {
        t.file = undefined;
        t.entry = undefined;
        keep(t);
      } else keep(t, t.status === "已暂停" ? "paused" : "failed");
      if (tasks.value[cursor] !== t) cursor = 0;
    }
  } finally {
    running = false;
    if (!closed && !offline.value) {
      for (const pane of panes)
        if (pane.path) void load(pane, pane.path, true, true);
    }
  }
}
function hover(e: DragEvent, remote: boolean) {
  target = remote;
  if (!paint && target !== over.value)
    paint = requestAnimationFrame(() => {
      paint = 0;
      over.value = target;
    });
  // Never consult the native drag payload over the local pane.
  if (remote && !closed) {
    const dt = e.dataTransfer;
    if (dt) dt.dropEffect = "copy";
  }
}
function leave(e: DragEvent) {
  if (
    e.relatedTarget instanceof Node &&
    (e.currentTarget as HTMLElement).contains(e.relatedTarget)
  )
    return;
  target = false;
  if (over.value && !paint)
    paint = requestAnimationFrame(() => {
      paint = 0;
      over.value = target;
    });
}
function clearHover() {
  target = false;
  over.value = false;
}
function drop(e: DragEvent, remote: boolean) {
  clearHover();
  if (!remote || closed) return;
  const payload = e.dataTransfer;
  if (!payload) return;
  const files = Array.from(payload.files);
  const items = Array.from(payload.items ?? []).filter(
    (item) => item.kind === "file",
  );
  const name = dragName;
  dragName = "";
  if (files.length) {
    files.forEach((file, i) => {
      const entry = items[i]?.webkitGetAsEntry?.();
      if (entry?.isDirectory) {
        enqueue(entry.name, true, 0, undefined, entry);
        return;
      }
      enqueue(file.name, true, file.size, file);
    });
  } else if (name) enqueue(name, true, 0);
}
function bytes(n: number) {
  return n < 1024
    ? n + " B"
    : n < 1048576
      ? (n / 1024).toFixed(1) + " KB"
      : (n / 1048576).toFixed(1) + " MB";
}
</script>
<template>
  <div class="files" @dragover.prevent @drop.prevent>
    <div v-if="compact" class="tools dock-head">
      <button :class="{ on: !showLocal }" @click="showLocal = false">
        远端</button
      ><button :class="{ on: showLocal }" @click="showLocal = true">本地</button
      ><button title="展开双栏" @click="emit('expand')"><Maximize2 /></button
      ><button title="隐藏文件侧栏" @click="emit('undock')"><X /></button>
    </div>
    <div
      class="tools connection"
      v-if="!compact || offline || status || warning || network"
    >
      <span class="link-state" :class="{ off: offline }"
        ><span></span
        >{{ network || warning || status || "SFTP · " + tab.host }}</span
      >
      <label v-if="tab.retry" class="resume"
        ><input type="checkbox" v-model="automatic" />自动重连</label
      >
      <button
        v-if="offline || (status && !status.startsWith('正在'))"
        :disabled="unsaved"
        :title="unsaved ? '请先保留编辑内容或放弃更改' : undefined"
        @click="emit('login')"
      >
        重新登录</button
      ><button
        v-if="offline && tab.retry"
        @click="
          automatic = true;
          reconnect();
        "
      >
        重试连接
      </button>
    </div>
    <p v-if="status">{{ status }}</p>
    <div v-else class="split">
      <div
        v-for="p in panes"
        v-memo="[
          p,
          compact,
          showLocal,
          p.remote && over,
          p.address,
          p.parent,
          p.busy,
          p.path,
          p.error,
          p.filter,
          p.limit,
          p.items,
          p.remote ? remoteItems : localItems,
          bookmarks[p.remote ? 1 : 0].includes(p.path),
          panes.some((x) => x.busy || !x.path),
        ]"
        v-show="!compact || p.remote !== showLocal"
        :key="String(p.remote)"
        class="pane"
        :class="{ over: p.remote && over }"
        @dragover.prevent.stop="hover($event, p.remote)"
        @dragleave="leave"
        @drop.prevent.stop="drop($event, p.remote)"
      >
        <b
          ><Server v-if="p.remote" /><Monitor v-else />{{
            p.remote ? tab.user + "@" + tab.host : "本地文件"
          }}
          <small>{{ p.busy ? "读取中…" : p.items.length + " 项" }}</small></b
        >
        <div class="tools">
          <button
            title="上级目录"
            :disabled="!p.parent || p.busy"
            @click="load(p, p.parent)"
          >
            <ArrowUp />
          </button>
          <input
            v-model="p.address"
            :disabled="p.busy"
            placeholder="输入路径后回车"
            @keydown.enter="load(p, p.address)"
          />
          <button
            v-if="p.remote"
            title="新建目录"
            :disabled="!p.path || p.busy"
            @click="dialog('mkdir')"
          >
            <FolderPlus />
          </button>
          <button
            :title="p.remote ? '远程目录书签' : '本地目录书签'"
            @click="marks($event, p)"
          >
            <Bookmark
              :fill="
                bookmarks[p.remote ? 1 : 0].includes(p.path)
                  ? 'currentColor'
                  : 'none'
              "
            />
          </button>
          <button
            title="刷新"
            @click="load(p, p.path || (p.remote ? '.' : ''))"
          >
            <RefreshCw />
          </button>
        </div>
        <div class="tools" v-if="compact || p.filter">
          <input
            type="search"
            v-model="p.filter"
            @keydown.esc="p.filter = ''"
            placeholder="筛选当前目录"
          />
          <small>{{ (p.remote ? remoteItems : localItems).length }}</small>
        </div>
        <small v-if="p.error" class="err">{{ p.error }}</small>
        <div class="head">
          <button @click="sort(p, 'name')">名称 <ChevronsUpDown /></button
          ><button @click="sort(p, 'size')">大小 <ChevronsUpDown /></button
          ><span v-if="p.remote" class="permissions">权限</span
          ><span v-else>类型</span><span>操作</span>
        </div>
        <div class="entries">
          <div
            v-for="[name, dir, size, mode] in (p.remote
              ? remoteItems
              : localItems
            ).slice(0, p.limit)"
            :key="name"
            class="entry"
            @contextmenu.prevent="fileMenu($event, p, name, dir, size, mode)"
            :draggable="!p.remote"
            @dragstart="
              dragName = name;
              $event.dataTransfer?.setData(
                'application/x-termnest-local',
                'file',
              );
            "
            @dragend="
              dragName = '';
              clearHover();
            "
          >
            <button
              :title="name"
              :disabled="!dir"
              @click="load(p, p.path.replace(/[\\/]$/, '') + '/' + name)"
            >
              <Folder v-if="dir" class="folder" /><FileText v-else /><span>{{
                name
              }}</span>
            </button>
            <small>{{ dir ? "—" : bytes(size) }}</small>
            <small v-if="p.remote" class="permissions">{{
              mode == null ? "—" : mode.toString(8).padStart(3, "0")
            }}</small>
            <small v-else>{{ dir ? "文件夹" : "文件" }}</small>
            <div class="ops">
              <button
                v-if="p.remote"
                title="远端操作"
                :disabled="p.busy"
                @click="fileMenu($event, p, name, dir, size, mode)"
              >
                <MoreHorizontal />
              </button>
              <button
                :title="p.remote ? '下载' : '上传'"
                :disabled="panes.some((x) => x.busy || !x.path)"
                @click="enqueue(name, !p.remote, size)"
              >
                <ArrowLeft v-if="p.remote" /><ArrowRight v-else />
              </button>
            </div>
          </div>
          <button
            v-if="(p.remote ? remoteItems : localItems).length > p.limit"
            @click="p.limit += 150"
          >
            显示更多
          </button>
        </div>
        <small>{{
          p.remote ? "松开文件上传到此目录" : "拖动文件到右栏，或点击箭头传输"
        }}</small>
      </div>
    </div>
    <div class="queue">
      <div class="tools">
        <b
          ><ArrowDownUp />传输队列 <small>{{ unfinished }}</small></b
        ><label
          class="resume"
          title="核对已有内容后只追加缺失部分，文件夹合并，不覆盖冲突文件"
          ><input type="checkbox" v-model="resumeMode" />校验续传</label
        ><button @click="clearHistory" title="移除完成、暂停和失败记录">
          清除记录
        </button>
      </div>
      <div class="queue-head" v-if="tasks.length">
        <span>文件名</span><span>进度</span><span>已传 / 大小</span
        ><span>状态</span><span>操作</span>
      </div>
      <div class="entries">
        <div v-if="!tasks.length" class="empty-queue">
          <HardDrive />暂无传输任务
        </div>
        <div v-for="t in tasks.slice(0, limit)" :key="t.key" class="task">
          <span :title="t.local + ' ⇄ ' + t.remote"
            >{{ t.upload ? "↑" : "↓" }} {{ t.name }}</span
          >
          <progress :value="t.done" :max="t.total || 1" /><small
            >{{ bytes(t.done) }} / {{ bytes(t.total) }}</small
          >
          <span :title="t.status" :class="{ success: t.status === '已完成' }">{{
            t.status
          }}</span>
          <div class="ops">
            <button v-if="!t.finished" :disabled="!!t.stopping" title="取消传输" @click="cancel(t)">
              <X />
            </button>
            <button
              v-if="t.status === '传输中'"
              title="暂停并保留进度"
              @click="cancel(t, true)"
            >
              <Pause />
            </button>
            <button
              v-if="
                t.finished &&
                !t.missing &&
                !['已完成', '已取消'].includes(t.status)
              "
              title="校验并继续"
              @click="retry(t)"
            >
              <Play />
            </button>
          </div>
        </div>
        <button v-if="tasks.length > limit" @click="limit += 100">
          显示更多任务
        </button>
      </div>
    </div>
    <div v-if="editor" class="veil" @keydown.esc="closeEditor">
      <form class="editor" @submit.prevent="editText(true)">
        <header>
          {{ selected
          }}<button type="button" :disabled="changing" @click="closeEditor">
            <X />
          </button>
        </header>
        <small
          >{{ editorPath }} · UTF-8 · 512 KiB 以内 ·
          替换原文件并保留普通权限，所有者或 ACL 可能改变</small
        >
        <div class="tools-row">
          <button
            type="button"
            :disabled="changing"
            @click="
              discard = false;
              externalEdit();
            "
          >
            <FilePenLine />{{
              external ? "载入已保存的副本" : "用外部编辑器打开"
            }}</button
          ><small v-if="external"
            >请保存并关闭外部窗口，再载入、检查并回传。副本为本机明文。</small
          >
        </div>
        <textarea
          spellcheck="false"
          v-model="text"
          :readonly="changing || external"
          @input="discard = false"
          @keydown.meta.s.prevent="editText(true)"
          @keydown.ctrl.s.prevent="editText(true)"
        />
        <p v-if="failure" role="alert">{{ failure }}</p>
        <button type="button" class="err" v-if="discard" @click="closeEditor">
          放弃未保存的更改
        </button>
        <button class="primary" :disabled="changing || discard || external">
          保存到远端
        </button>
      </form>
    </div>
    <div v-if="action" class="veil" @keydown.esc="!changing && (action = '')">
      <form @submit.prevent="change">
        <fieldset :disabled="changing">
          <header>
            {{ labels[action]
            }}<button type="button" :disabled="changing" @click="action = ''">
              <X />
            </button>
          </header>
          <small>{{ panes[1].path }} / {{ selected }}</small>
          <small v-if="failure" class="err">{{ failure }}</small>
          <template v-if="action === 'choose'">
            <small v-if="changing">正在读取文件…</small
            ><button v-else type="button" @click="editText(false)">
              重新读取
            </button>
          </template>
          <template v-else>
            <label
              >{{
                action === "delete"
                  ? "将永久删除此项及所有子项。输入完整名称确认"
                  : action === "chmod"
                    ? "三位八进制权限，例如 644 或 755"
                    : "新名称"
              }}
              <input
                required
                v-model="value"
                :pattern="action === 'chmod' ? '[0-7]{3}' : undefined"
            /></label>

            <button
              class="primary"
              :disabled="
                changing || (action === 'delete' && value !== selected)
              "
            >
              {{ changing ? "处理中…" : labels[action] }}
            </button>
          </template>
        </fieldset>
      </form>
    </div>
  </div>
</template>
<style scoped>
.files,
.pane,
.queue {
  display: flex;
  flex-direction: column;
  min-height: 0;
}
.files {
  flex: 1;
  min-width: 0;
  background: var(--base);
  font-size: 13px;
}
.connection,
.tools,
.resume,
.ops,
.link-state,
.pane > b,
.queue b,
.empty-queue {
  display: flex;
  align-items: center;
}
.connection {
  background: var(--panel);
  gap: 14px;
  min-height: 32px;
  padding: 0 14px;
  border-bottom: 1px solid var(--line);
}
.link-state {
  gap: 7px;
  margin-right: auto;
  color: var(--ink);
  overflow-wrap: anywhere;
}
.link-state span {
  height: 6px;
  width: 6px;
  flex: none;
  border-radius: 50%;
  background: var(--mint);
}
.off span {
  background: var(--danger);
}
.resume {
  gap: 6px;
  white-space: nowrap;
  font-size: 12px;
}
.split {
  display: grid;
  flex: 1;
  min-height: 0;
  grid-template-columns: repeat(2, minmax(0, 1fr));
}
.pane {
  container-type: inline-size;
  background: var(--base);
}
.pane + .pane {
  border-left: 1px solid var(--line);
}
.pane > b,
.queue b {
  color: var(--text);
  font-weight: 540;
  gap: 8px;
  font-size: 13px;
}
.pane > b {
  padding: 11px 13px 6px;
  white-space: nowrap;
  overflow: hidden;
}
.pane > b small {
  margin-left: auto;
  font-weight: 400;
  font-size: 12px;
}
.pane > b svg,
.queue b svg {
  color: var(--accent);
}
.pane > small {
  padding: 6px 13px;
  border-top: 1px solid var(--line);
  font-size: 12px;
}
.pane.over {
  background: var(--tint);
  box-shadow: inset 0 0 0 2px var(--focus);
}
.pane.over > small {
  color: var(--accent);
}
.tools {
  gap: 3px;
  padding: 4px 8px 9px;
}
.tools input:not([type="checkbox"]) {
  font: 12px var(--mono);
  padding: 6px 9px;
  background: var(--base);
}
button:disabled {
  cursor: default;
  pointer-events: none;
}
button {
  font: inherit;
}
.tools button {
  padding: 6px;
}
.entries {
  overflow: auto;
  flex: 1;
}
.entry,
.head,
.queue-head,
.task {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 78px 52px 58px;
  align-items: center;
  padding: 0 9px 0 13px;
  height: 27px;
  gap: 3px;
}
.head,
.queue-head {
  min-height: 26px;
  height: 26px;
  background: var(--panel);
  color: var(--muted);
  font-size: 12px;
  border-block: 1px solid var(--line);
}
.head button {
  padding: 2px 0;
  color: inherit;
  justify-content: flex-start;
  gap: 4px;
}
.head button svg {
  width: 11px;
}
.head > span:last-child {
  text-align: center;
}
.entry {
  border-radius: 5px;
}
.entry:hover,
.task:hover {
  background: var(--tint);
}
.entry > button:first-child {
  padding: 3px 0;
  justify-content: flex-start;
  color: var(--text);
}
.entry > button:first-child:hover {
  background: none;
}
.entry small {
  font-size: 12px;
  color: var(--muted);
}
.ops {
  justify-content: flex-end;
}
.ops button {
  padding: 5px;
  color: var(--muted);
}
.ops button:hover {
  color: var(--accent);
}
.entry svg:not(.folder) {
  color: var(--muted);
}
span,
b,
.task small {
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
svg.lucide {
  width: 15px;
  height: 15px;
}
.queue {
  height: 26%;
  min-height: 108px;
  border-top: 1px solid var(--line);
  background: var(--base);
}
.queue .tools {
  padding: 6px 10px 6px 14px;
  gap: 10px;
}
.queue b {
  margin-right: auto;
}
.queue b small {
  background: var(--tint);
  color: var(--accent);
  padding: 0 6px;
  border-radius: 4px;
}
.queue-head,
.task {
  grid-template-columns: minmax(0, 1fr) 18% 23% 19% 56px;
  gap: 12px;
}
.task progress {
  accent-color: var(--focus);
  width: 100%;
  height: 6px;
}
.success {
  color: var(--mint);
}
.empty-queue {
  height: 100%;
  justify-content: center;
  gap: 8px;
  color: var(--muted);
}
.empty-queue svg {
  width: 19px;
  height: 19px;
}
.err {
  color: var(--danger);
  overflow-wrap: anywhere;
}
@container (max-width:370px) {
  .entry,
  .head {
    grid-template-columns: minmax(0, 1fr) 65px 56px;
  }
  .entry > small:nth-child(3),
  .head > span:nth-child(3) {
    display: none;
  }
}
.editor {
  width: min(820px, 90vw);
}
.editor textarea {
  height: 48vh;
  resize: vertical;
  color: var(--text);
  background: var(--base);
  border: 1px solid var(--line);
  border-radius: 8px;
  font: 14px/1.5 var(--mono);
  padding: 12px;
  tab-size: 4;
  white-space: pre;
  overflow: auto;
}
</style>
