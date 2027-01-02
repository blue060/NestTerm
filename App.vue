<script setup lang="ts">
import { bindings, defaultsKeys, allowedKeys, keyMap, validateKeyboard } from "./preferences";
import {
  ref,
  computed,
  watch,
  onMounted,
  onBeforeUnmount,
  nextTick,
} from "vue";
import {
  type Tree,
  type Branch,
  geometry,
  leaves,
  mapTree,
  divide,
} from "./layout";
import {Cloud as CloudIcon} from "lucide-vue-next";
import Remote from "./Remote.vue";
import {wallpaper,motion,wallError} from "./wallpaper";
import Wallpaper from "./Wallpaper.vue";
import Archive from "./Archive.vue";
import SidebarGrip from "./SidebarGrip.vue";
import { library } from "./macros";
import { Channel, invoke } from "@tauri-apps/api/core";
import {
  Code,
  NotebookText,
  CircleDot,
  Highlighter,
  Key,
  GitFork,
  Settings,
  Info,
  Shield,
  RefreshCw,
  Eye,
  EyeOff,
  Waypoints,
  Zap,
  Radio,
  Activity,
  Star,
  Copy,
  PanelRight,
  ArrowLeftRight,
  Home,
  ArrowRight,
  PanelLeft,
  Settings2,
  FolderPlus,
  Folder,
  ChevronRight,
  ChevronDown,
  ChevronsDownUp,
  History,
  Keyboard,
  Monitor,
  Network,
  LockKeyhole,
  Terminal,
  Columns2,
  Rows2,
  FolderOpen,
  Plus,
  Search,
  Server,
  SquareTerminal,
  Pencil, Trash2,
  X,
  KeyRound,
} from "lucide-vue-next";
import { showMenu, popup } from "./menu";
import ContextMenu from "./ContextMenu.vue";
import { addressId, type Address } from "./mirror";
import Cloud from "./Cloud.vue";
import { passwordChange, type PasswordHooks } from "./sync";
import Rules from "./Rules.vue";
import Keys from "./Keys.vue";
import Macros from "./Macros.vue";
import { recording, playing, interrupt, macroNotice } from "./macros";
import { ruleWarning } from "./rules";
import { live } from "./sessions";
import { ListCollapse, List, Check, Cable } from "lucide-vue-next";
import WelcomeArt from "./WelcomeArt.vue";
import {
  look,
  options,
  names,
  fonts,
  defaults,
  current,
  choose,
} from "./appearance";
import CommandBar from "./CommandBar.vue";
const commandBar = ref<InstanceType<typeof CommandBar>>();
import Vitals from "./Vitals.vue";
import Files from "./Files.vue";
import { forgetQueue } from "./queue";
import Shell from "./Shell.vue";
import { groupsFor, normalize } from "./groups";
const blank = {
  interactive: false,
  tags: "",
  steps: [] as {
    expect: string;
    send: string;
    regex: boolean;
    sensitive: boolean;
  }[],
  startup: "",
  env: "",
  heartbeat: 25,
  socks: false,
  proxyUser: "",
  proxyHost: "",
  proxyPort: 8080,
  device: "",
  baud: 115200,
  bits: 8,
  stops: 1,
  parity: "none",
  flow: "none",
  local: false,
  localProgram: "",
  protocol: "SSH",
  note: "",
  remoteDir: "",
  historyLines: 5000,
  target: "127.0.0.1",
  targetPort: 5432,
  jumpId: "",
  favorite: false,
  keyPath: "",
  importedKey: false,
  stored: false,
  name: "",
  host: "",
  port: 22,
  user: "",
  group: "",
  id: "",
};
type Host = typeof blank;
const remoteHost = (host: Host) => host.protocol !== "串口" && host.protocol !== "本地终端";
const hosts = ref<Host[]>(
    JSON.parse(localStorage.hosts || "[]").map((h: Host) => ({
      ...blank,
      ...h,
      group: normalize(h.group ?? ""),
    })),
  ),
  q = ref(""),
  draft = ref(blank),
  mode = ref(""),
  password = ref(""),
  fp = ref(""),
  error = ref("");
watch(hosts, (v) => (localStorage.hosts = JSON.stringify(v)), { deep: true });
const favorites = ref(false);
const folded = ref(new Set<string>(JSON.parse(localStorage.folded || "[]")));
watch(folded, (v) => (localStorage.folded = JSON.stringify([...v])), {
  deep: true,
});
const groups = computed(() =>
  groupsFor(
    favorites.value ? hosts.value.filter((h) => h.favorite) : hosts.value,
    q.value,
    folded.value,
  ),
);
const paths = computed(() =>
  groupsFor(hosts.value, "", new Set()).filter((g) => g.g),
);
const method = computed({
  get: () =>
    draft.value.interactive
      ? "interactive"
      : keyMode.value
        ? "key"
        : "password",
  set: (v: string) => {
    draft.value.interactive = v === "interactive";
    keyMode.value = v === "key";
    password.value = "";
  },
});
const question = ref<{
  id: string;
  instructions: string;
  prompts: string[];
  answers: string[];
}>();
async function answerChallenge(cancel = false) {
  const q = question.value;
  if (!q) return;
  question.value = undefined;
  try {
    await invoke("answer", { id: q.id, values: cancel ? null : q.answers });
  } catch (e) {
    error.value = String(e);
  }
}
async function promptLogin(
  id: string,
  p: Route,
  test: boolean,
  files: boolean,
) {
  const out = new Channel<{ instructions: string; prompts: string[] }>();
  out.onmessage = (q) => {
    question.value = { ...q, id, answers: q.prompts.map(() => "") };
    nextTick(() =>
      document.querySelector<HTMLInputElement>(".challenge input")?.focus(),
    );
  };
  try {
    await invoke("interactive", { id, profile: p, test, files, out });
  } finally {
    question.value = undefined;
  }
}
const keyMode = ref(false),
  useStored = ref(false),
  remember = ref(false),
  busy = ref(false);
function pinKey(h: Host) {
  return JSON.stringify([
    h.host.toLowerCase(),
    h.port,
    ...(h.jumpId ? [h.jumpId] : []),
  ]);
}
function direct(h: Host) {
  return {
    id: h.id,
    host: h.host,
    port: h.port,
    user: h.user,
    keyPath: h.keyPath,
    ...(h.interactive ? { interactive: true } : {}),
    ...(h.proxyHost
      ? {
          proxy: {
            ...(h.socks ? { socks: true } : {}),
            host: h.proxyHost,
            port: h.proxyPort,
            ...(h.proxyUser ? { user: h.proxyUser } : {}),
          },
        }
      : {}),
    pin: localStorage.getItem(pinKey(h)) || "",
  };
}
type Route = ReturnType<typeof direct> & {
  jump?: { profile: Route; stored: boolean } | null;
};
function profile(h: Host, seen = new Set<string>()): Route {
  const node: Route = direct(h);
  if (h.jumpId) {
    seen.add(h.id);
    const gateway = hosts.value.find(
      (g) => g.id === h.jumpId && remoteHost(g),
    );
    node.jump =
      gateway && !seen.has(gateway.id) && seen.size <= 5
        ? { profile: profile(gateway, seen), stored: gateway.stored }
        : null;
  }
  return node;
}
function checkJump(h: Host) {
  let node = profile(h);
  while (node.jump !== undefined) {
    const j = node.jump;
    if (!j || !j.profile.pin || !(j.stored || j.profile.keyPath)) return false;
    node = j.profile;
  }
  return true;
}
function chainAllowed(h: Host) {
  if (!remoteHost(h) || h.interactive) return false;
  const seen = new Set([draft.value.id]);
  let current: Host | undefined = h;
  while (current) {
    if (seen.has(current.id) || seen.size > 5) return false;
    seen.add(current.id);
    const next: string = current.jumpId;
    if (!next) return true;
    current = hosts.value.find((x) => x.id === next);
  }
  return false;
}
// Match the vault identity. Changing a proxy does not change the SSH credential.
function credentialIdentity(h: Host) {
  return JSON.stringify([h.id, pinKey(h), h.host, h.user, h.keyPath, h.interactive]);
}
function copyHost(h: Host) {
  edit({ ...h, id: "", stored: false, importedKey: false,
    keyPath: h.importedKey ? "" : h.keyPath, name: h.name + " 副本" });
}
async function forget(h: Host) {
  if (!h.stored) return;
  await invoke("forget", { profile: profile(h) });
  h.stored = false;
  localStorage.setItem("password-forgotten:"+h.id,"1");
  draft.value.stored = false;
  if (h.importedKey) {
    if (draft.value.keyPath === h.keyPath) {
      draft.value.keyPath = "";
      keyMode.value = false;
    }
    draft.value.importedKey = h.importedKey = false;
    h.keyPath = "";
  }
}
const localEditor = computed(() => draft.value.protocol === "本地终端");
const storeOnSave=computed(()=>!!password.value && !draft.value.interactive && remoteHost(draft.value))
async function update(action: "save" | "forget" | "delete", saveSecret=false) {
  if (busy.value) return;
  busy.value = true;
  error.value = "";
  try {
    let h = draft.value;
    if (action === "save" && remoteHost(h) && proxyPassword.value)
      throw "请先将代理密码存入钥匙串或清空密码框";
    if (action === "save" && localEditor.value) {
      const program = h.localProgram.trim();
      const absolute = /Win/.test(navigator.platform)
        ? /^[a-z]:[\\/]/i.test(program)
        : program.startsWith("/") && !program.startsWith("//");
      if (/[\r\n\0]/.test(program) || (!absolute && !/^[\p{L}\p{N}_.-]*$/u.test(program)) || [".", ".."].includes(program)) {
        pane.value = "终端";
        throw "请输入程序名或本机绝对路径，不支持命令参数";
      }
      h = {
        ...blank, id: h.id, name: h.name.trim() || h.localProgram || "本地终端",
        local: true, protocol: "本地终端", host: "本机", localProgram: h.localProgram,
        group: h.group, tags: h.tags, favorite: h.favorite, note: h.note, historyLines: h.historyLines,
      };
    } else if (action === "save" && h.protocol === "串口") {
      if (!h.device) throw "请选择串口设备";
      h = {
        ...blank, id: h.id, protocol: "串口", name: h.name.trim() || h.device, host: h.device,
        device: h.device, baud: h.baud, bits: h.bits, stops: h.stops, parity: h.parity, flow: h.flow,
        group: h.group, tags: h.tags, favorite: h.favorite, note: h.note, historyLines: h.historyLines,
      };
    } else if (action === "save") {
      checkProxy(h);
      if (
        h.steps.length > 16 ||
        h.steps.some((r) => !r.expect.trim() || r.send.includes("\n"))
      )
        throw "请填写登录提示，每次仅发送一行";
      if (
        !Number.isInteger(h.heartbeat) ||
        h.heartbeat < 5 ||
        h.heartbeat > 600 ||
        h.env.length > 4096 ||
        h.env
          .split("\n")
          .some((l) => l && !/^[a-zA-Z_][a-zA-Z0-9_]*=[^\0\r]*$/.test(l)) ||
        /[\r\n\0]/.test(h.startup)
      )
        throw "请检查终端保活、环境变量或启动命令";
      if (
        !h.host ||
        !h.user ||
        !Number.isInteger(h.port) ||
        h.port < 1 ||
        h.port > 65535 ||
        (keyMode.value && !h.keyPath) ||
        !Number.isInteger(h.targetPort) ||
        h.targetPort < 1 ||
        h.targetPort > 65535
      )
        throw "请检查主机、用户名、端口、隧道及认证信息";
      h.name ||= h.host;
    }
    if (action === "save" && remoteHost(h) && !checkJump(h))
      throw "请先验证跳板机并保存凭据或配置无口令私钥";
    if (
      (action === "delete" || h.interactive || !remoteHost(h)) &&
      hosts.value.some((x) => x.jumpId === h.id && !!h.id)
    )
      throw "其他主机正在使用该跳板机，请先移除关联";
    const old = hosts.value.find((a) => a.id === h.id);
    if (!keyMode.value) h.keyPath = "";
    if (h.protocol !== "串口") h.device = "";
    const changed = old && credentialIdentity(old) !== credentialIdentity(h);
    if (action === "save" && changed && old?.importedKey && h.keyPath === old.keyPath)
      throw "修改登录目标前，请先清除导入凭据或选择其他密钥。请保留原始导出文件。";
    if (saveSecret) {
      if (!password.value || h.interactive || h.protocol==="串口") throw "请填写登录密码或私钥口令";
      const p=profile(h);
      if(old?.stored && changed)
        throw "连接信息已改变，请先确认主机修改，再保存新的凭据";
      if(!p.pin&&!challenge.value){
        challenge.value=await invoke<string>("probe",{host:h.host,port:h.port,jump:p.jump,proxy:p.proxy})
        return
      }
      const id=h.id||crypto.randomUUID()
      const pin=p.pin||challenge.value
      await invoke("save_credential",{profile:{...p,id,pin},password:password.value,files:h.protocol==="SFTP"})
      password.value=""
      localStorage.setItem(pinKey(h),pin)
      h.stored=true
      if(!h.id)h.id=id
      passwordChange.value++;
    }
    if (old && (action === "forget" || (action === "save" && changed))) await forget(old);
    if (action === "forget") { password.value = ""; return; }
    if (action === "delete" && old) {
      const identity = JSON.stringify(profile(old));
      if (tabs.value.some(t => t.id === old.id && t.closeWarning))
        throw "该主机仍有未保存的编辑或未完成的传输，请先处理对应标签";
      for (const t of tabs.value.filter((t) => t.owner === identity))
        close(t.sid, true);
      if (typeof indexedDB !== "undefined") await forgetQueue(identity);
      localStorage.removeItem("dirs:" + identity);
      localStorage.removeItem("bookmarks:" + identity);
      await forget(old);
    }
    if (action === "delete") {
      recent.value=recent.value.filter(id=>id!==h.id)
      localStorage.recent=JSON.stringify(recent.value)
      hosts.value = hosts.value.filter((x) => x.id !== h.id);
      cancel();
      return;
    }
    password.value = "";
    h.group = normalize(h.group);
    if (!old) {
      h.id ||= crypto.randomUUID();
      hosts.value.push(h);
    } else hosts.value[hosts.value.findIndex((a) => a.id === h.id)] = h;
    mode.value = "";
  } catch (e) {
    error.value = String(e);
  } finally {
    busy.value = false;
  }
}
const tree = ref<Tree>("");
let parked: Tree = "";
const ids = computed(() => leaves(tree.value));
const stage = ref<HTMLElement>();
const stageSize = ref({width:0, height:0});
watch(stage, (element, _, onCleanup) => {
  if (!element || typeof ResizeObserver === "undefined") return;
  const observer = new ResizeObserver(([entry]) => {
    const {width, height} = entry.contentRect;
    if (width && height) stageSize.value = {width, height};
  });
  observer.observe(element);
  onCleanup(() => observer.disconnect());
}, {flush:"post"});
const layout = computed(() => geometry(tree.value, stageSize.value.width, stageSize.value.height));
function replacePane(old: string, id: string) {
  tree.value = mapTree(tree.value, (k) =>
    k === old ? id : k === id ? old : k,
  );
  if (active.value === old) active.value = id;
}
const secondary = computed({
  get: () => ids.value.find((k) => k !== active.value) || "",
  set: (id: string) => {
    if (!id) tree.value = "";
    else if (secondary.value) replacePane(secondary.value, id);
    else addPane(id, vertical.value);
  },
});
const vertical = ref(false);
function addPane(id: string, rows: boolean) {
  if (!active.value || !id) return;
  if (!secondary.value) {
    vertical.value = rows;
    parked = "";
  }
  tree.value = divide(tree.value || active.value, active.value, id, rows);
}
function split(rows: boolean, nested = false) {
  if (secondary.value && !nested) {
    if (vertical.value === rows) tree.value = "";
    else if (typeof tree.value !== "string") {
      tree.value.rows = rows;
      vertical.value = rows;
    }
    return;
  }
  const spare = tabs.value.find(
    (t) => !t.files && !ids.value.includes(t.sid) && t.sid !== active.value,
  );
  if (spare) addPane(spare.sid, rows);
  else if (primary.value) void tool(rows ? "rows" : "cols");
}
const canSplit = computed(
  () =>
    tabs.value.some((t) => t.sid === active.value && !t.files) &&
    tabs.value.filter((t) => !t.files).length > 1,
);
function selectTab(id: string) {
  if (ids.value.includes(id)) {
    active.value = id;
    return;
  }
  if (!secondary.value && leaves(parked).includes(id)) {
    tree.value = typeof parked === "string" ? "" : parked;
    if (typeof parked !== "string") vertical.value = parked.rows;
    parked = "";
    active.value = id;
    return;
  }
  if (secondary.value && tabs.value.find((t) => t.sid === id)?.files)
    parked = tree.value;
  if (secondary.value && !tabs.value.find((t) => t.sid === id)?.files)
    replacePane(active.value, id);
  else {
    tree.value = "";
    active.value = id;
  }
}
// A new standalone tab should leave the current split available on return.
function showStandalone(id: string) {
  if (secondary.value) parked = tree.value;
  tree.value = "";
  active.value = id;
}
const protocols=["VNC","FTP","S3"]
type Restored={id:string;label:string;up:boolean;paused:boolean}
onMounted(async()=>{
 try{
 const [queue,failed]=(await invoke<[Restored[],number]>("storage_restore"))||[[],0]
 if(failed)restoreWarning.value=failed+" 个传输任务无法解密，已保留。请检查钥匙串和队列文件。"
 if(queue?.length)openRemote("传输恢复",queue)
 }catch(e){restoreWarning.value=String(e)}
})
const restoreWarning=ref("")
function openRemote(kind:string,restored?:Restored[]){
 const sid=crypto.randomUUID()
 tabs.value.push({...blank,local:true,files:true,sid,restored,remoteKind:kind,name:kind,owner:"remote:"+sid,retry:null})
 if (!restored || !active.value) selectTab(sid)
}
const tabs = ref<
    (Host & {
      owner: string;
      remoteKind?:string;restored?:Restored[];
      locked?: string;
      closeWarning?: string;
      x11?: ReturnType<typeof direct>;
      files: boolean;
      sid: string;
      retry: ReturnType<typeof profile> | null;
    })[]
  >([]),
  active = ref("");
const autoRestore = ref(localStorage.autoRestore === "true");

function resize(
  event: PointerEvent,
  bar: ReturnType<typeof geometry>["bars"][number],
) {
  const target = event.currentTarget as HTMLElement,
    box = target.parentElement!.getBoundingClientRect();
  target.setPointerCapture(event.pointerId);
  let frame = 0;
  target.onpointermove = (e) => {
    if (!target.hasPointerCapture(e.pointerId)) return;
    const v = bar.node.rows
      ? (((e.clientY - box.top) * 100) / box.height - bar.y) / bar.h
      : (((e.clientX - box.left) * 100) / box.width - bar.x) / bar.w;
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(
      () => (bar.node.ratio = Math.max(10, Math.min(90, v * 100))),
    );
  };
  target.onlostpointercapture = () => (target.onpointermove = null);
}
function nudge(bar: ReturnType<typeof geometry>["bars"][number], n: number) {
  bar.node.ratio = Math.max(10, Math.min(90, bar.ratio + n));
}
type Snapshot = {
  layout?: Tree;
  views: { owner: string; files: boolean; auto: boolean; stored: boolean }[];
  active: number;
  second: number;
  ratio: number;
  vertical: boolean;
};
function readSnapshot(): Snapshot | null {
  try {
    const data = JSON.parse(localStorage.workspace || "null");
    if (!Array.isArray(data?.views) || !data.views.length) return null;
    // Keep view indices stable when an old or incomplete item must be skipped.
    const views: Snapshot["views"] = data.views.map((v: Snapshot["views"][number] | null) => ({
      owner: typeof v?.owner === "string" ? v.owner : "",
      files: v?.files === true,
      auto: v?.auto === true,
      stored: v?.stored === true,
    }));
    const seen = new Set<number>();
    function layout(node: unknown, depth = 0): Tree {
      if (typeof node === "string") {
        const i = Number(node);
        if (!node || !Number.isInteger(i) || !views[i]?.owner || views[i].files || seen.has(i)) return "";
        seen.add(i);
        return String(i);
      }
      if (!node || typeof node !== "object" || depth > 64) return "";
      const branch = node as Branch;
      const a = layout(branch.a, depth + 1), b = layout(branch.b, depth + 1);
      if (!a || !b) return a || b;
      return {a, b, rows: branch.rows === true, ratio: Number.isFinite(branch.ratio)
        ? Math.min(90, Math.max(10, branch.ratio)) : 50};
    }
    return {views, layout: layout(data.layout), vertical: data.vertical === true,
      active: Number.isInteger(data.active) ? data.active : -1,
      second: Number.isInteger(data.second) ? data.second : -1,
      ratio: Number.isFinite(data.ratio) ? data.ratio : 50};
  } catch {
    return null;
  }
}
const restorable = computed(() => tabs.value.filter((t) => !t.local));
const previous = ref(readSnapshot());
let pendingLayout = "",
  layoutTimer = 0;
function flushLayout() {
  clearTimeout(layoutTimer);
  layoutTimer = 0;
  if (!pendingLayout) return;
  try {
    localStorage.workspace = pendingLayout;
    pendingLayout = "";
  } catch {
    console.warn("工作区存储空间不足");
  }
}
window.addEventListener("pagehide", flushLayout);
onBeforeUnmount(() => {
  flushLayout();
  window.removeEventListener("pagehide", flushLayout);
});
watch(autoRestore, (v) => (localStorage.autoRestore = String(v)));
watch(
  () =>
    JSON.stringify({
      views: restorable.value.map((t) => ({
        owner: t.owner,
        files: t.files,
        auto: !!t.retry,
        stored: t.stored,
      })),
      active: restorable.value.findIndex((t) => t.sid === active.value),
      second: restorable.value.findIndex((t) => t.sid === secondary.value),
      layout: mapTree(tree.value || parked, (id) => {
        const i = restorable.value.findIndex((t) => t.sid === id);
        return i < 0 ? "" : String(i);
      }),
      ratio: 50,
      vertical: vertical.value,
    }),
  (v) => {
    if (previous.value && !restorable.value.length) return;
    if (!localStorage.workspace) {
      pendingLayout = v;
      flushLayout();
      return;
    }
    pendingLayout = v;
    if (!layoutTimer) layoutTimer = window.setTimeout(flushLayout, 32);
    previous.value = null;
  },
);
async function restore() {
  const snapshot = previous.value;
  if (!snapshot || restorable.value.length) return;

  const views = snapshot.views.map((v) => {
    const h = hosts.value.find(
      (x) => remoteHost(x) && checkJump(x) && JSON.stringify(profile(x)) === v.owner,
    );
    if (!h) return;
    const canResume =
      v.auto && ((v.stored && h.stored) || (!v.stored && !!h.keyPath));
    const t = {
      ...h,
      stored: v.stored,
      sid: crypto.randomUUID(),
      files: v.files,
      owner: v.owner,
      steps: [],
      startup: "",
      retry: canResume ? profile(h) : null,
      locked: canResume ? "正在恢复…" : "需要登录",
    };
    tabs.value.push(t);
    return tabs.value.at(-1)!;
  });
  active.value = views[snapshot.active]?.sid || views.find(t => t)?.sid || "";
  if (!active.value) {
    localStorage.removeItem("workspace");
    previous.value = null;
    restoreWarning.value = "上次工作区的主机已删除或配置已变更，请从主机列表重新连接";
    return;
  }
  const other = views[snapshot.second];
  vertical.value = snapshot.vertical;
  if (snapshot.layout) {
    const restored = mapTree(
      snapshot.layout,
      (i) => views[Number(i)]?.sid || "",
    );
    if (typeof restored !== "string") {
      vertical.value = restored.rows;
      if (!views[snapshot.active]) active.value = leaves(restored)[0];
      if (leaves(restored).includes(active.value)) tree.value = restored;
      else parked = restored;
    }
  } else if (
    canSplit.value &&
    !views[snapshot.active]?.files &&
    other &&
    !other.files &&
    other.sid !== active.value
  )
    tree.value = {
      a: active.value,
      b: other.sid,
      rows: snapshot.vertical,
      ratio: Math.min(80, Math.max(20, snapshot.ratio || 50)),
    };
  previous.value = null;
  const todo = views.filter((t) => t?.retry);
  async function worker() {
    while (todo.length) {
      const t = todo.shift();
      if (!t || !tabs.value.includes(t)) continue;
      try {
        await invoke("authenticate", {
          id: t.sid,
          profile: t.retry,
          password: "",
          source: t.stored ? "stored" : "once",
        });
        if (!tabs.value.includes(t)) {
          await invoke("discard_pending", { id: t.sid });
          continue;
        }
        t.locked = "";
      } catch (e) {
        t.locked = String(e);
      }
    }
  }
  await Promise.all([worker(), worker()]);
}
onMounted(() => {
  if (autoRestore.value) void restore();
});
let replacing = "";
const key = computed(() => pinKey(draft.value));
const proxyPassword = ref("");
watch(mode, () => (proxyPassword.value = ""));
watch(
  () => [
    draft.value.socks,
    draft.value.proxyHost,
    draft.value.proxyPort,
    draft.value.proxyUser,
  ],
  () => (proxyPassword.value = ""),
);
async function proxySecret(remove: boolean) {
  const h = draft.value;
  busy.value = true;
  tested.value = error.value = "";
  try {
    checkProxy(h);
    if (!h.proxyHost || !h.proxyUser) throw "请填写代理地址和用户名";
    const pending = invoke("proxy_secret", {
      proxy: direct(h).proxy,
      password: remove ? null : proxyPassword.value,
    });
    proxyPassword.value = "";
    await pending;
    tested.value = remove ? "代理凭据已删除" : "代理凭据已保存至系统钥匙串";
  } catch (e) {
    error.value = String(e);
  } finally {
    busy.value = false;
  }
}
function changeProtocol() {
  const h = draft.value;
  error.value = password.value = proxyPassword.value = challenge.value = tested.value = "";
  h.local = h.protocol === "本地终端";
  if (h.local && !h.localProgram && /^(?:pwsh|powershell|cmd)(?:\.exe)?$/i.test(h.startup.trim())) {
    h.localProgram = h.startup.trim();
    h.startup = "";
  }
  if (remoteHost(h) && !h.user && (h.host === "本机" || h.host === h.device)) h.host = "";
  if (h.protocol === "串口") pane.value = "串口";
}
function edit(h = blank) {
  if (busy.value) return;
  ++seq;
  pane.value = "属性";
  password.value = "";
  reveal.value = false;
  tested.value = "";
  challenge.value = "";
  error.value = "";
  keyMode.value = !!h.keyPath;
  draft.value = { ...h, steps: (h.steps || []).map((r) => ({ ...r })) };
  mode.value = "编辑";
  nextTick(() =>
    document.querySelector<HTMLInputElement>(".host-page input")?.focus(),
  );
}
let seq = 0;
function cancel() {
  seq++;
  password.value = "";
  mode.value = "";
}
const fileMode = ref(false);

type Action = "normal" | "dock" | "monitor" | "rows" | "cols" | "duplicate";
const action = ref<Action>("normal"),
  watchId = ref(""),
  dockId = ref("");
const docked = computed(
  () =>
    !primary.value?.files &&
    tabs.value.find(
      (t) =>
        t.sid === dockId.value && !t.locked && t.owner === primary.value?.owner,
    )?.sid,
);
watch(active, () => (watchId.value = ""));

function hostFields(t: Host): Host {
  return Object.fromEntries(
    Object.keys(blank).map((k) => [k, t[k as keyof Host]]),
  ) as Host;
}
function tool(kind: Action) {
  const t = primary.value;
  if (!t || t.locked) return;
  if (kind === "monitor" && watchId.value) {
    watchId.value = "";
    return;
  }
  if (kind === "dock" && docked.value) {
    dockId.value = "";
    return;
  }
  void open(t, kind === "dock", "", kind);
}
async function open(
  h: Host,
  files = h.protocol === "SFTP",
  replace = "",
  kind: Action = "normal",
) {
  if (busy.value) return;
  if (mode.value === "正在验证主机") cancel();
  if ("x11" in h && h.x11) {
    openX(h, kind);
    return;
  }
  if (h.local || !remoteHost(h)) {
    openLocal(kind, remoteHost(h) ? undefined : h);
    return;
  }
  if ("sid" in h) {
    const tab = h as (typeof tabs.value)[number];
    const current = hosts.value.find((x) => x.id === tab.id) ?? hostFields(tab);
    if (JSON.stringify(profile(current)) !== tab.owner) {
      error.value = "主机配置已变更，请重新连接";
      mode.value = "连接失败";
      return;
    }
    h = current;
  }
  if (!checkJump(h)) {
    mode.value = "连接失败";
    error.value = "跳板机不可用，请检查主机配置和已验证的凭据";
    return;
  }
  action.value = kind;

  const old =
    files &&
    tabs.value.find((t) => t.files && t.owner === JSON.stringify(profile(h)));
  if (old && !replace) {
    if (kind === "dock" && !old.locked) dockId.value = old.sid;
    else selectTab(old.sid);
    return;
  }
  replacing = replace;
  if (replace) {
    const current =
      hosts.value.find((x) => x.id === h.id) ||
      (h.id.startsWith("quick-") ? h : null);
    if (
      !current ||
      JSON.stringify(profile(current)) !==
        tabs.value.find((t) => t.sid === replace)?.owner
    )
      return;
    h = current;
  }
  error.value = "";
  useStored.value = h.stored;
  remember.value = false;
  fileMode.value = files;
  draft.value = { ...h, steps: (h.steps || []).map((r) => ({ ...r })) };
  // Rust checks the pinned key on the actual connection before reading any credential.
  if (profile(h).pin && ((h.stored || h.keyPath) && !h.interactive || (kind !== "normal" && primary.value?.retry))) {
    fp.value = profile(h).pin;
    verifiedLogin();
    return;
  }
  mode.value = "正在验证主机";
  const n = ++seq;
  try {
    const hash = await invoke<string>("probe", {
      host: h.host,
      port: h.port,
      proxy: profile(h).proxy,
      ...(h.jumpId ? { jump: profile(h).jump } : {}),
    });
    if (seq !== n || mode.value !== "正在验证主机" || draft.value.id !== h.id) return;
    fp.value = hash;
    const saved = localStorage.getItem(key.value);
    if (saved && saved !== hash)
      throw "主机密钥已更改，连接被拒绝。请联系管理员核对。";
    if (!saved) mode.value = "首次连接";
    else verifiedLogin();
  } catch (e) {
    if (seq === n && mode.value === "正在验证主机" && draft.value.id === h.id) {
      error.value = String(e);
      mode.value = "连接失败";
    }
  }
}
function verifiedLogin() {
  if ((useStored.value || draft.value.keyPath) && !draft.value.interactive) {
    mode.value = "正在连接";
    void login();
  } else mode.value = "登录";
}
function trust() {
  localStorage.setItem(key.value, fp.value);
}
async function login() {
  if (busy.value) return;
  busy.value = true;
  error.value = "";
  const id = crypto.randomUUID(),
    h = draft.value;
  const source = h.interactive
    ? "once"
    : useStored.value
      ? "stored"
      : remember.value
        ? "save"
        : "once";
  const auto = source !== "once" || (!!h.keyPath && !password.value);
  try {
    const result = h.interactive
      ? promptLogin(id, { ...profile(h), pin: fp.value }, false, fileMode.value)
      : invoke("authenticate", {
          id,
          profile: { ...profile(h), pin: fp.value },
          source,
          password: useStored.value ? "" : password.value,
        });
    password.value = "";
    await result;
    if (
      !hosts.value.some((x) => x.id === h.id) &&
      h.id.startsWith("quick-") &&
      (source === "save" || saveQuick.value)
    ) {
      hosts.value.push({ ...h });
    }
    if (source === "save") {
      hosts.value.find((a) => a.id === h.id)!.stored = true;
      passwordChange.value++;
    }
    if (action.value === "monitor") {
      if (!primary.value || primary.value.files || primary.value.owner !== JSON.stringify(profile(h))) {
        await invoke("discard_pending", { id });
        cancel();
        return;
      }
      watchId.value = id;
      cancel();
      return;
    }
    const tab = {
      ...h,
      owner: JSON.stringify(profile(h)),
      stored: source !== "once",
      sid: id,
      files: fileMode.value,
      steps: replacing || action.value !== "normal" ? [] : h.steps,
      startup: replacing || action.value !== "normal" ? "" : h.startup,
      retry: auto ? profile(h) : null,
    };
    const index = tabs.value.findIndex((t) => t.sid === replacing);
    if (index >= 0) {
      tabs.value[index] = tab;
      if (ids.value.includes(replacing)) replacePane(replacing, id);
      if (active.value === replacing) active.value = id;
    } else {
      if (action.value === "dock") dockId.value = id;
      else if (action.value === "rows" || action.value === "cols") {
        addPane(id, action.value === "rows");
      } else {
        showStandalone(id);
      }
      tabs.value.push(tab);
    }
    if (hosts.value.some((x) => x.id === h.id)) {
      recent.value = [h.id, ...recent.value.filter((x) => x !== h.id)].slice(
        0,
        10,
      );
      localStorage.recent = JSON.stringify(recent.value);
    }
    quick.value = "";
    cancel();
  } catch (e) {
    error.value = String(e);
    useStored.value = false;
    mode.value = error.value.includes("主机指纹已改变") ? "连接失败" : "登录";
  } finally {
    busy.value = false;
  }
}
function paneStyle(id: string) {
  return docked.value === id ? {} : layout.value.panes.get(id) || {};
}
const closing = ref(""),
  confirmClose = ref(localStorage.confirmClose === "true");
watch(confirmClose, (v) => (localStorage.confirmClose = String(v)));
function close(id: string, force = false) {
  if (!force && (confirmClose.value || tabs.value.find(t => t.sid === id)?.closeWarning)) {
    closing.value = id;
    return;
  }
  parked = mapTree(parked, (k) => (k === id ? "" : k));
  if (ids.value.includes(id)) {
    tree.value = mapTree(tree.value, (k) => (k === id ? "" : k));
    if (active.value === id) active.value = ids.value[0] || "";
    if (typeof tree.value === "string") tree.value = "";
    else vertical.value = tree.value.rows;
  }
  tabs.value = tabs.value.filter((t) => t.sid !== id);
  if (active.value === id) selectTab(tabs.value.at(-1)?.sid || "");
}
const mac = /Mac/.test(navigator.platform),
  vaultName = /Win/.test(navigator.platform) ? "Windows 凭据管理器" : "系统钥匙串",
  mod = mac ? "⌘" : "Ctrl ⇧";
const sidebar = ref(localStorage.navHidden !== "true"),
  quick = ref(""),
  quickError = ref(""),
  saveQuick = ref(false);
const address = ref<HTMLInputElement>(),
  search = ref<HTMLInputElement>();
const recent = ref<string[]>(JSON.parse(localStorage.recent || "[]"));
const homeFolded = ref(new Set<string>());
const rootClosed = ref(false);
const filtering = computed(() => !!quick.value.trim());
function hostDescription(h: Host) {
  if (h.protocol === "本地终端") return h.localProgram || "系统默认 Shell";
  if (h.protocol === "串口") return h.device;
  const host = h.host.includes(":") && !h.host.startsWith("[") ? "[" + h.host + "]" : h.host;
  return h.user + "@" + host + ":" + h.port;
}
function hostTitle(h: Host) {
  const detail = hostDescription(h);
  return !detail || detail === h.name ? h.name : h.name + " · " + detail;
}
const homeGroups = computed(() => {
  const query = quick.value.trim().toLowerCase().replace(/^ssh:\/\//, "");
  const matches = hosts.value.filter(host => !query ||
    [host.name, host.group, host.tags, host.host, hostDescription(host)]
      .some(value => value?.toLowerCase().includes(query)));
  return groupsFor(matches, "", query ? new Set<string>() : homeFolded.value);
});
function foldHome() {
  rootClosed.value = !rootClosed.value;
  homeFolded.value.clear();
}
const primary = computed(() => tabs.value.find((t) => t.sid === active.value));

let dragged = "";
function reorder(id: string) {
  const from = tabs.value.findIndex((t) => t.sid === dragged),
    to = tabs.value.findIndex((t) => t.sid === id);
  if (from >= 0 && to >= 0 && from !== to)
    tabs.value.splice(to, 0, ...tabs.value.splice(from, 1));
  dragged = "";
}
function showQuick() {
  empty();
  nextTick(() => address.value?.focus());
}
const empty = () => {
  quick.value = quickError.value = "";
  showStandalone("");
};
function toggle() {
  sidebar.value = !sidebar.value;
  localStorage.navHidden = String(!sidebar.value);
}
function focusSearch() {
  sidebar.value = true;
  nextTick(() => search.value?.focus());
}
const mappingText = ref(""),
  mappingStatus = ref("");
function importBindings() {
  try {
    keyMap.value = validateKeyboard(JSON.parse(mappingText.value));
    mappingStatus.value = "已应用";
  } catch {
    mappingStatus.value = "组合无效或重复，请参照导出的格式";
  }
}
watch(keyMap, (v) => (localStorage.bindings = JSON.stringify(v)), {
  deep: true,
});
function bindKey(id: string, value: string) {
  const other = defaultsKeys.find((k) => keyMap.value[k] === value);
  if (other) keyMap.value[other] = keyMap.value[id];
  keyMap.value[id] = value;
}
function shortcut(e: KeyboardEvent) {
  if(e.target instanceof Element && e.target.closest(".vnc-screen"))return;
  if (question.value) {
    if (e.key === "Escape") {
      e.stopPropagation();
      void answerChallenge(true);
    }
    return;
  }
  if (
    (playing.value || recording.value) &&
    e.key === "Escape" &&
    !panel.value
  ) {
    e.preventDefault();
    e.stopPropagation();
    interrupt(active.value);
    return;
  }
  if (closing.value || panel.value) {
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      closing.value = panel.value = "";
    }
    return;
  }
  if (popup.value) return;
  if (mode.value && e.key === "Escape" && !busy.value) {
    e.stopPropagation();
    cancel();
    return;
  }
  if (settings.value && e.key === "Escape") {
    settings.value = false;
    return;
  }
  if (
    settings.value ||
    mode.value ||
    e.isComposing ||
    e.keyCode === 229 ||
    e.altKey ||
    !(mac ? e.metaKey : e.ctrlKey && e.shiftKey) ||
    document.querySelector(".files:not(.parked) .veil,.terminal .veil")
  )
    return;
  if (
    commandBar.value &&
    e.shiftKey &&
    (e.code === "KeyP" || e.key.toLowerCase() === "p")
  ) {
    e.preventDefault();
    e.stopPropagation();
    if (!e.repeat) commandBar.value.open("quick");
    return;
  }
  const letter = /^Key[A-Z]$/.test(e.code)
    ? e.code.slice(-1).toLowerCase()
    : e.key.toLowerCase();
  const k = defaultsKeys.find((id) => keyMap.value[id] === letter) || "";
  if (k === "l" || k === "j") {
    e.stopPropagation();
    e.preventDefault();
    if (!e.repeat) {
      if (k === "l") openLocal();
      else launch();
    }
    return;
  }
  if (/^Digit[1-9]$/.test(e.code)) {
    const tab = tabs.value[Number(e.code.slice(-1)) - 1];
    if (tab) {
      e.preventDefault();
      e.stopPropagation();
      selectTab(tab.sid);
    }
    return;
  }
  if (k === "t") {
    e.stopPropagation();
    e.preventDefault();
    if (!e.repeat) newTab();
    return;
  }
  if (["k", "b", "n"].includes(k)) {
    e.stopPropagation();
    e.preventDefault();
    if (e.repeat) return;
  }
  if (k === "k") {
    e.preventDefault();
    showQuick();

  }
  if (k === "n") {
    e.preventDefault();
    edit();
  }
  if (k === "b") {
    e.preventDefault();
    toggle();
  }
}
onMounted(() => window.addEventListener("keydown", shortcut, true));
onBeforeUnmount(() => window.removeEventListener("keydown", shortcut, true));
function quickConnect() {
  const value = quick.value.trim();
  if (!value) {
    address.value?.focus();
    return;
  }
  const exact = hosts.value.filter(h=>h.name===value)
  const known = exact.length===1?exact[0]:undefined;
  if(exact.length>1){quickError.value="有多个同名主机，请从下方选择";return}
  if (known) {
    void open(known);
    return;
  }
  const match =
    /^(?:ssh:\/\/)?(?:([^\s@/:]+)@)?(\[[a-f0-9:]+\]|[^\s@/:]+)(?::(\d{1,5}))?$/i.exec(
      value,
    );
  if (!match || Number(match[3] ?? 22) < 1 || Number(match[3] ?? 22) > 65535) {
    quickError.value = "请输入 用户名@主机:端口，例如 dev@192.0.2.1:22";
    return;
  }
  const [, user, raw, number] = match,
    host = raw.replace(/^\[|\]$/g, ""),
    port = Number(number ?? 22);
  const candidates = hosts.value.filter(
    (h) => remoteHost(h) && h.host.toLowerCase() === host.toLowerCase() &&
      h.port === port && (!user || h.user === user),
  );
  if (candidates.length > 1) {
    quickError.value = "这个地址有多个连接配置，请从下方选择";
    return;
  }
  if (candidates.length === 1) {
    void open(candidates[0]);
    return;
  }
  if (!user) {
    quickError.value = "请在地址前补充用户名，例如 dev@" + value;
    address.value?.focus();
    return;
  }
  saveQuick.value = false;
  void open({
    ...blank,
    id: "quick-" + crypto.randomUUID(),
    user,
    host,
    port,
    name: host,
  });
}
const settings = ref(false),
  section = ref("外观");
const pages = [
  ["外观", Monitor],
  ["终端", SquareTerminal],
  ["键盘", Keyboard],
  ["会话", History],
  ["SFTP", Folder],
  ["同步", RefreshCw],
  ["安全", Shield],
  ["关于", Info],
] as const;
const securityQuery=ref("")
const securityHosts=computed(()=>hosts.value.filter(h=>remoteHost(h)&&
  [h.name,h.group,h.user,h.host].some(v=>v?.toLowerCase().includes(securityQuery.value.trim().toLowerCase()))))
const fixedCredentialHelper=ref(false)
watch(section, async page=>{
 if(page==="安全"&&mac)fixedCredentialHelper.value=await invoke("credential_backend").then(v=>v==="fixed-mac",()=>false)
})
watch(settings, (opened) => {
  if (opened) section.value = "外观";
});
function foldAll() {
  folded.value = folded.value.size
    ? new Set()
    : new Set(paths.value.map((n) => n.g));
}
let revealTab = 0;
function revealActiveTab() {
  cancelAnimationFrame(revealTab);
  revealTab = requestAnimationFrame(() => {
    const tab = document.querySelector<HTMLElement>(".tab-strip > button.on");
    const strip = tab?.parentElement;
    if (!tab || !strip || strip.scrollWidth <= strip.clientWidth) return;
    tab.scrollIntoView?.({ block: "nearest", inline: "nearest" });
  });
}
watch(active, revealActiveTab);
let tabObserver: ResizeObserver | undefined;
onMounted(() => {
  const strip = document.querySelector(".tab-strip");
  if (!strip || typeof ResizeObserver === "undefined") return;
  tabObserver = new ResizeObserver(revealActiveTab);
  tabObserver.observe(strip);
});
onBeforeUnmount(() => {
  tabObserver?.disconnect();
  cancelAnimationFrame(revealTab);
});
function moveHost(h: Host, dir: number) {
  const i = hosts.value.indexOf(h);
  for (let j = i + dir; j >= 0 && j < hosts.value.length; j += dir) {
    if (hosts.value[j].group === h.group) {
      hosts.value.splice(i, 1);
      hosts.value.splice(j, 0, h);
      return;
    }
  }
}
function openX(h: Host, kind: Action = "normal") {
  const x11 = direct(h);
  if (!x11.pin || h.jumpId || h.proxyHost) {
    mode.value = "连接失败";
    error.value = "请先用普通 SSH 验证主机指纹。X11 仅支持直连。";
    return;
  }
  const sid = crypto.randomUUID();
  tabs.value.push({
    ...hostFields(h),
    name: h.name.replace(/ · X11$/, "") + " · X11",
    local: true,
    x11,
    sid,
    owner: "x11:" + sid,
    retry: null,
    files: false,
  });
  if (kind === "rows" || kind === "cols") addPane(sid, kind === "rows");
  else showStandalone(sid);
}
function renameHost(){
 const h=hosts.value.find(v=>v.id===draft.value.id)
 const name=draft.value.name.trim()
 if(!h || !name){error.value="请输入主机名称";return}
 h.name=name
 for(const t of tabs.value) if(t.id===h.id && !t.remoteKind)t.name=name
 cancel()
}
function hostMenu(e: MouseEvent, h: Host) {
  if (busy.value) return;
  showMenu(e, [
    { label: "连接终端", icon: SquareTerminal, run: () => open(h, false) },
    ...(!remoteHost(h)
      ? []
      : [
          {
            label: "X11 转发连接 · OpenSSH",
            icon: Monitor,
            run: () => openX(h),
          },
        ]),
    ...(!remoteHost(h)
      ? []
      : [{ label: "打开 SFTP", icon: FolderOpen, run: () => open(h, true) }]),
    {
      label: h.favorite ? "取消收藏" : "收藏主机",
      icon: Star,
      separator: true,
      run: () => (h.favorite = !h.favorite),
    },
    { label: "上移", icon: ChevronRight, run: () => moveHost(h, -1) },
    { label: "下移", icon: ChevronDown, run: () => moveHost(h, 1) },
    { label:"重命名", icon:Pencil, run:()=>{edit(h);mode.value="重命名";nextTick(()=>document.querySelector<HTMLInputElement>("#rename-host")?.select())} },
    { label: "编辑主机", icon: Pencil, run: () => edit(h) },
    {
      label: "复制配置",
      icon: Copy,
      run: () => copyHost(h),
    },
    { label:"删除主机", danger:true, icon:Trash2, separator:true, run:()=>{edit(h);mode.value="确认删除"} },
  ]);
}
function tabMenu(e: MouseEvent, t: (typeof tabs.value)[number]) {
  if(t.restored)return showMenu(e,[{label:"关闭标签",icon:X,run:()=>close(t.sid)}]);
  if(t.remoteKind)return showMenu(e,[{label:"新建 "+t.remoteKind,icon:Plus,run:()=>openRemote(t.remoteKind!)},{label:"关闭标签",icon:X,run:()=>close(t.sid)}])
  const activate = () => selectTab(t.sid);
  showMenu(e, [
    {
      label: t.local ? "新建本地终端" : t.files ? "打开终端" : "打开 SFTP",
      icon: t.local || t.files ? SquareTerminal : FolderOpen,
      run: () => t.local ? openLocal() : open(t, !t.files),
    },
    ...(!t.files && !t.locked
      ? [
          {
            label: "复制终端会话",
            icon: Copy,
            run: () => open(t, false, "", "duplicate"),
          },
          {
            label: "左右分屏",
            icon: Columns2,
            separator: true,
            run: () => {
              activate();
              split(false, true);
            },
          },
          {
            label: "上下分屏",
            icon: Rows2,
            run: () => {
              activate();
              split(true, true);
            },
          },
          ...(secondary.value
            ? [
                {
                  label: "取消分屏",
                  icon: SquareTerminal,
                  run: () => {
                    activate();
                    secondary.value = "";
                  },
                },
              ]
            : []),
        ]
      : []),
    { label: "关闭标签页", icon: X, separator: true, run: () => close(t.sid) },
  ]);
}
function scrollTabs(e: WheelEvent) {
  const strip = e.currentTarget as HTMLElement;
  if (
    strip.scrollWidth <= strip.clientWidth ||
    e.ctrlKey ||
    Math.abs(e.deltaX) >= Math.abs(e.deltaY)
  )
    return;
  e.preventDefault();
  strip.scrollLeft += e.deltaY * (e.deltaMode === 1 ? 24 : 1);
}
function tabList(e: MouseEvent) {
  showMenu(
    e,
    tabs.value.map((t, i) => ({
      label: i + 1 + "  " + t.name,
      icon: t.sid === active.value ? Check : t.files ? FolderOpen : Terminal,
      run: () => selectTab(t.sid),
    })),
  );
}
const pane = ref("属性"),
  challenge = ref(""),
  tested = ref(""),
  reveal = ref(false);
const ports = ref<string[]>([]);
async function refreshPorts() {
  try {
    ports.value = await invoke<string[]>("serial_ports");
  } catch (e) {
    error.value = String(e);
  }
}
watch(pane, (v) => {
  if (v === "串口") void refreshPorts();
});
function checkProxy(h: Host) {
  if (
    h.proxyHost &&
    (!Number.isInteger(h.proxyPort) ||
      h.proxyPort < 1 ||
      h.proxyPort > 65535 ||
      h.jumpId)
  )
    throw "请检查代理端口，代理与跳板机不能同时设置";
}
const hostPages = [
  ["属性", Settings],
  ["代理", Network],
  ["隧道", Waypoints],
  ["跳板机", Server],
  ["终端", SquareTerminal],
  ["串口", Cable],
  ["SFTP", Folder],
] as const;
watch(
  [draft, keyMode, password],
  () => {
    challenge.value = "";
    tested.value = "";
  },
  { deep: true, flush: "sync" },
);
async function testConnection() {
  if (busy.value) return;
  const h = {
    ...draft.value,
    keyPath: keyMode.value ? draft.value.keyPath : "",
  };
  error.value = tested.value = "";
  busy.value = true;
  try {
    if (h.protocol === "串口") {
      await invoke("test_serial", {
        path: h.device,
        baud: h.baud,
        line: { bits: h.bits, stops: h.stops, parity: h.parity, flow: h.flow },
      });
      tested.value = "串口已成功打开并关闭";
      return;
    }
    checkProxy(h);
    if (
      !h.host ||
      !h.user ||
      !Number.isInteger(h.port) ||
      h.port < 1 ||
      h.port > 65535 ||
      (keyMode.value && !h.keyPath)
    )
      throw "请填写主机、端口、用户名和认证信息";
    if (!checkJump(h)) throw "请先验证跳板机";
    const p = profile(h);
    const hash = await invoke<string>("probe", {
      host: h.host,
      port: h.port,
      jump: p.jump,
      proxy: p.proxy,
    });
    if (
      (p.pin && p.pin !== hash) ||
      (challenge.value && challenge.value !== hash)
    )
      throw "主机密钥已变更，已拒绝连接";
    if (!p.pin && !challenge.value) {
      challenge.value = hash;
      return;
    }
    const stored =
      !password.value &&
      hosts.value.some(
        (x) => x.stored && JSON.stringify(profile(x)) === JSON.stringify(p),
      );
    if (h.interactive)
      await promptLogin(
        crypto.randomUUID(),
        { ...p, pin: hash },
        true,
        h.protocol === "SFTP",
      );
    else
      await invoke("test_connection", {
        profile: { ...p, pin: hash },
        source: stored ? "stored" : "once",
        password: password.value,
        files: h.protocol === "SFTP",
      });
    password.value = "";
    localStorage.setItem(pinKey(h), hash);
    challenge.value = "";
    tested.value = h.protocol + (stored ? " 认证成功" : " 认证成功 · 测试未保存新密码");
  } catch (e) {
    error.value = String(e);
  } finally {
    busy.value = false;
  }
}
const plusLocal = ref(localStorage.plusLocal === "true");
watch(plusLocal, (v) => (localStorage.plusLocal = String(v)));
function newTab() {
  if (plusLocal.value) openLocal();
  else launch();
}
const managed = ref<string[]>([]);
watch(keyMode, async (enabled) => {
  if (enabled && mode.value === "编辑" && "__TAURI_INTERNALS__" in window) {
    try {
      const rows = await invoke<{ path: string }[]>("manage_keys", {
        action: "list",
        name: "",
        pass: "",
      });
      managed.value = rows.map((k) => k.path);
    } catch {
      managed.value = [];
    }
  }
});
function useKey(path: string, existing = false) {
  panel.value = "";
  edit(existing ? hosts.value.find((h) => h.keyPath === path) : undefined);
  keyMode.value = true;
  draft.value.keyPath = path;
}
watch(active, (_, old) => {
  if (old) interrupt(old);
});
const knownPaths = computed(() =>
  Array.from(
    new Set([
      ...managed.value,
      ...hosts.value.map((h) => h.keyPath).filter(Boolean),
    ]),
  ),
);
function openLocal(kind: Action = "normal", preset?: Host) {
  const sid = crypto.randomUUID();
  tabs.value.push({
    ...blank,
    name: "本地终端",
    host: "本机",
    ...(preset ? hostFields(preset) : {}),
    local: true,
    sid,
    owner: preset ? JSON.stringify(profile(preset)) : "local",
    retry: null,
    files: false,
  });
  if (kind === "rows" || kind === "cols") {
    addPane(sid, kind === "rows");
  } else {
    showStandalone(sid);
  }
}
const logFilter = ref("");
const filteredLog = computed(() =>
  logFilter.value
    ? note.value
        .split("\n")
        .filter((l) => l.toLowerCase().includes(logFilter.value.toLowerCase()))
        .join("\n")
    : note.value,
);
const panel = ref(""),
  needle = ref(""),
  cursor = ref(0),
  finder = ref<HTMLInputElement>(),
  results = ref<HTMLDivElement>();
watch(panel, () => {
  if (panel.value !== "命令宏") macroIndex.value = -1;
  if (panel.value !== "终端日志") note.value = logFilter.value = "";
});
function launch(name = "快速操作") {
  panel.value = name;
  needle.value = "";
  cursor.value = 0;
  nextTick(() =>
    (
      finder.value ||
      document.querySelector<HTMLTextAreaElement>(".launcher textarea")
    )?.focus(),
  );
}
function terminalTool(name: string) {
  if (!live.has(active.value)) {
    launch(name);
    return;
  }
  commandBar.value?.open("sync");
}
const note = ref("");
const tools = [
  { name: "代码片段", icon: Code, run: () => commandBar.value?.open("quick") },
  {
    name: "SFTP",
    icon: Folder,
    run: () =>
      primary.value && !primary.value.local
        ? open(primary.value, true)
        : launch("SFTP"),
  },
  {
    name: "终端日志",
    icon: NotebookText,
    run: () => {
      note.value = live.get(active.value)?.logger?.read() || "";
      launch("终端日志");
    },
  },
  {
    name: "命令宏",
    icon: CircleDot,
    run: () => {
      launch("命令宏");
    },
  },
  {
    name: "关键词高亮",
    icon: Highlighter,
    run: () => launch("关键词高亮"),
  },
  { name: "密钥管理器", icon: Key, run: () => launch("密钥管理器") },
  { name: "同步输入", icon: GitFork, run: () => terminalTool("同步输入") },
  { name: "全局搜索", icon: Search, run: () => launch() },
  { name: "偏好设置", icon: Settings, run: () => (settings.value = true) },
];
const toolOrder = ref<string[]>(JSON.parse(localStorage.toolOrder || "[]"));
watch(toolOrder, (v) => (localStorage.toolOrder = JSON.stringify(v)));
const sortedTools = computed(() =>
  [...tools].sort(
    (a, b) =>
      (toolOrder.value.indexOf(a.name) + 1 || 99) -
      (toolOrder.value.indexOf(b.name) + 1 || 99),
  ),
);
function moveTool(name: string, d: number) {
  const order = sortedTools.value.map((t) => t.name),
    i = order.indexOf(name);
  if (i + d >= 0 && i + d < order.length) {
    order.splice(i, 1);
    order.splice(i + d, 0, name);
    toolOrder.value = order;
  }
}
const hiddenTools = ref<string[]>(JSON.parse(localStorage.hiddenTools || "[]"));
watch(hiddenTools, (v) => (localStorage.hiddenTools = JSON.stringify(v)));
const toolbar = computed(() =>
  sortedTools.value.filter(
    (t) =>
      !hiddenTools.value.includes(t.name) ||
      t.name === "偏好设置" ||
      t.name === "全局搜索",
  ),
);
function toggleTool(name: string) {
  hiddenTools.value = hiddenTools.value.includes(name)
    ? hiddenTools.value.filter((x) => x !== name)
    : [...hiddenTools.value, name];
}
const macroIndex = ref(-1);
const choices = computed(() => {
  const files = panel.value === "SFTP",
    all = panel.value === "快速操作";
  const rows = [
    ...(all?protocols.map(name=>({name,icon:Monitor,group:"连接",run:()=>openRemote(name)})):[]),
    ...(all || files
      ? [
          {
            name: "新建主机",
            icon: Plus,
            group: "快速操作",
            run: () => {
              edit();

              if (files) draft.value.protocol = "SFTP";
            },
          },
        ]
      : []),
    ...(!files
      ? [
          {
            name: "本地终端",
            icon: SquareTerminal,
            group: "快速操作",
            run: () => openLocal(),
          },
        ]
      : []),
    ...(all ? tools.slice(0, 2).map((t) => ({ ...t, group: "快速操作" })) : []),
    ...tabs.value
      .filter((t) => all || (live.has(t.sid) && !files))
      .map((t) => ({
        name: t.name,
        icon: Terminal,
        group: "已打开",
        run: () => {
          const k = panel.value;
          selectTab(t.sid);
          if (!all)
            nextTick(() =>
              k === "选择日志会话" ? tools[2].run() : terminalTool(k),
            );
        },
      })),
    ...hosts.value
      .filter((h) => !files || remoteHost(h))
      .map((h) => ({
        name: h.name,
        extra: [h.host, h.group, h.tags, h.user].join(" "),
        icon: Terminal,
        group: "打开新的主机",
        run: () => open(h, files || h.protocol === "SFTP"),
      })),
    ...(all
      ? library.value.map((m, i) => ({
          name: m.name,
          group: "宏",
          icon: CircleDot,
          run: () => {
            macroIndex.value = i;
            launch("命令宏");
          },
        }))
      : []),
    ...(all
      ? tools
          .slice(2)
          .filter((t) => t.name !== "全局搜索")
          .map((t) => ({ ...t, group: "工具" }))
      : []),
  ];
  return rows.filter((r) =>
    (r.name + ("extra" in r ? r.extra : ""))
      .toLowerCase()
      .includes(needle.value.trim().toLowerCase()),
  );
});
function pick(i: number) {
  const item = choices.value[i];
  if (item) {
    const k = panel.value;
    item.run();
    if (panel.value === k) panel.value = "";
  }
}
function move(n: number) {
  const count = choices.value.length;
  if (count) {
    cursor.value = (cursor.value + n + count) % count;
    results.value
      ?.querySelectorAll("button")
      [cursor.value]?.scrollIntoView({ block: "nearest" });
  }
}
const resumeDefault = ref(localStorage.resumeDefault === "true"),
  migrationPicker = ref<HTMLInputElement>(),
  withPasswords = ref(false),
  syncMsg = ref("");
watch(resumeDefault, (v) => (localStorage.resumeDefault = String(v)));
const passwordHooks:PasswordHooks = {
  targets:()=>hosts.value.filter(h=>remoteHost(h) && !h.keyPath && !h.interactive &&
    !h.jumpId && !h.proxyHost && (h.stored || !localStorage.getItem("password-forgotten:"+h.id)))
    .map(h=>({profile:direct(h),stored:h.stored})),
  restored(targets){
    for(const {profile:p} of targets){
      const h=hosts.value.find(h=>h.id===p.id);
      if(h && remoteHost(h) && !h.interactive && !h.jumpId && !h.proxyHost && !h.keyPath &&
        addressId(h)===addressId(p) && direct(h).pin===p.pin) h.stored=true;
    }
  }
};
function addresses() {
  return hosts.value
    .filter(remoteHost)
    .map(({ name, host, port, user, group }) => ({
      name,
      host,
      port,
      user,
      group,
    }));
}
function syncAddresses(rows: Address[]) {
  const local = hosts.value.filter(remoteHost);
  const byId = new Map(local.map((h) => [addressId(h), h]));
  const keys = new Set(rows.map(addressId));
  const deleted = local.filter((h) => !keys.has(addressId(h)));
  for (const h of deleted) {
    const extras = Object.keys(blank).filter(
      (k) => !["id", "host", "user", "port", "name", "group"].includes(k),
    ) as (keyof Host)[];
    if (
      extras.some((k) => JSON.stringify(h[k]) !== JSON.stringify(blank[k])) ||
      localStorage.getItem("bookmarks:" + JSON.stringify(profile(h))) ||
      tabs.value.some((t) => t.id === h.id) ||
      hosts.value.some((t) => t.jumpId === h.id)
    )
      throw Error("该主机有本机配置、凭据或正在使用，请手动处理：" + h.name);
  }
  if (mode.value) throw Error("正在编辑或连接主机，稍后请重新同步");
  const next = rows.map((r) => ({
    ...(byId.get(addressId(r)) || { ...blank, id: crypto.randomUUID() }),
    ...r,
  }));
  hosts.value = [...next, ...hosts.value.filter((h) => !remoteHost(h))];
}
const migrationFile = ref<File>();
const migrationPassword = ref("");
const importing = ref(false);
function chooseMigration(event: Event) {
  migrationFile.value = (event.target as HTMLInputElement).files?.[0];
  (event.target as HTMLInputElement).value = "";
  withPasswords.value = !!migrationFile.value?.name.toLowerCase().endsWith(".json");
  migrationPassword.value = "";
  syncMsg.value = "";
}
async function importTermora() {
  const file = migrationFile.value;
  if (!file || importing.value) return;
  importing.value = true;
  const saveCredentials = withPasswords.value;
  const password = migrationPassword.value;
  try {
    if (file.size > 8 * 1024 * 1024) throw Error("文件超过 8 MiB");
    const text = (await file.text()).trim();
    const [items, skipped, available, missing = 0] = await invoke<[Address[], number, number, number]>("import_termora", { text, password });
    const before = hosts.value.length;
    if (migrationFile.value !== file) return;
    mergeHosts(items);
    syncMsg.value += "，重复 " + (items.length - hosts.value.length + before) +
      " 台，非 SSH 或信息不全 " + skipped + " 台";
    if (missing && saveCredentials) syncMsg.value += "。文件中有 " + missing + " 台主机缺少对应私钥，请从 Termora 同时导出主机和密钥";
    if (!available) syncMsg.value += "。未找到 SSH 凭据，连接时需手动认证";
    else if (!saveCredentials) syncMsg.value += "。已选择仅导入地址，未保存凭据";
    else {
      const keys = new Set(items.map(addressId));
      const targets = hosts.value.filter(h => keys.has(addressId(h)) && !h.stored &&
        !h.keyPath && !h.interactive && remoteHost(h)).map(h => direct(h));
      if (targets.length) {
        const [saved, failed, paths] = await invoke<[string[], number, [string,string][]]>("import_passwords", { text, password, targets });
        const ids = new Set(saved);
        const importedKeys = new Map(paths);
        if(saved.length)passwordChange.value++;
        for (const host of hosts.value) {
          if (!ids.has(host.id) || host.stored || host.keyPath || host.interactive ||
              !targets.some(t => t.id === host.id && addressId(t) === addressId(host))) continue;
          host.keyPath = importedKeys.get(host.id) ?? "";
          host.importedKey = importedKeys.has(host.id);
          host.stored = true;
        }
        syncMsg.value += "，文件含 " + available + " 个认证项，已保存密码 " + (saved.length - paths.length) + " 个、私钥 " + paths.length + " 个" + (failed ? "，失败 " + failed + " 个。请确认导出时勾选「我的密钥」、认证项无重复且凭据库可写" : "");
      } else syncMsg.value += "。已有凭据或使用其他认证方式，未覆盖";
    }
    migrationFile.value = undefined;
  } catch (error) {
    syncMsg.value = String(error);
  } finally {
    importing.value = false;
    migrationPassword.value = "";
  }
}
watch([section, settings], () => {
  migrationFile.value = undefined;
  migrationPassword.value = "";
  syncMsg.value = "";
});
async function exportList() {
  try {
    const saved = await invoke<boolean>("export_addresses", { data: JSON.stringify(addresses(), null, 2) });
    syncMsg.value = saved ? "已导出地址簿，不包含密码或私钥" : "";
  } catch (error) {
    syncMsg.value = String(error);
  }
}
function mergeHosts(list: unknown[]) {
  if (!Array.isArray(list) || list.length > 1000) throw Error("无效地址簿");
  const added: Host[] = [];
  for (const row of list) {
    if (!row || typeof row !== "object") throw Error("无效主机");
    const { name, host, port, user, group } = row as Host;
    if (
      ![name, host, user, group].every(
        (x) =>
          typeof x === "string" && x.length <= 256 && !/[\x00-\x1f]/.test(x),
      ) ||
      !host ||
      !name ||
      !user ||
      !Number.isInteger(port) ||
      port < 1 ||
      port > 65535
    )
      throw Error("无效主机");
    if (
      ![...hosts.value, ...added].some(
        (x) => x.host === host && x.user === user && x.port === port,
      )
    )
      added.push({
        ...blank,
        name,
        host,
        port,
        user,
        group: normalize(group),
        id: crypto.randomUUID(),
      });
  }
  hosts.value.push(...added);
  syncMsg.value = "新增 " + added.length + " 台主机";
}
</script>
<template>
  <video v-if="look.wall==='image'&&motion" class="wall-video" :src="wallpaper" autoplay muted loop playsinline disablepictureinpicture @error="wallError='视频播放失败，请使用 H.264 MP4'"></video>
  <div
    v-if="panel"
    class="veil"
    @click.self="panel = ''"
    @keydown.esc="panel = ''"
  >
    <Rules v-if="panel === '关键词高亮'" @close="panel = ''" />
    <Keys
      v-else-if="panel === '密钥管理器'"
      :targets="tabs.filter((t) => t.files && !t.remoteKind && !t.locked)"
      :paths="[...new Set(hosts.map((h) => h.keyPath).filter(Boolean))]"
      @close="panel = ''"
      @loaded="managed = $event"
      @use="useKey($event)"
      @edit="useKey($event, true)"
    />
    <Macros
      :initial="macroIndex"
      v-else-if="panel === '命令宏'"
      :sid="active"
      @close="panel = ''"
    />
    <div v-else-if="panel === '终端日志'" class="launcher journal">
      <strong
        ><SquareTerminal /> 终端日志 · {{ primary?.name || "本地归档" }}</strong
      ><small
        >仅保留最近约 256 KiB
        输出。关闭会话清除内存记录，手动加密归档保留在本机。</small
      >
      <div class="logfilter">
        <Search /><input placeholder="筛选输出行" v-model="logFilter" /><small
          >{{ filteredLog ? filteredLog.split("\n").length : 0 }} 行</small
        >
      </div>
      <textarea
        readonly
        :value="filteredLog"
        placeholder="开始记录后，可在此查看终端输出"
      />
      <Archive :value="note" @show="note = $event" />
      <div class="host-end">
        <button @click="panel = ''">关闭</button
        ><button @click="note = live.get(active)?.logger?.read() || ''">
          刷新</button
        ><button
          @click="
            live.get(active)?.logger?.clear();
            note = '';
          "
        >
          清空</button
        ><button
          v-if="live.get(active)?.logger"
          @click="
            live.get(active)?.logger?.toggle();
            panel = '';
          "
        >
          {{ live.get(active)?.logger?.enabled ? "停止记录" : "开始记录" }}
        </button>
      </div>
    </div>
    <div v-else class="launcher">
      <input
        ref="finder"
        :placeholder="
          panel === '快速操作' ? '搜索点什么 …' : panel + ' · 搜索主机或会话'
        "
        v-model="needle"
        @input="cursor = 0"
        @keydown.down.prevent="move(1)"
        @keydown.up.prevent="move(-1)"
        @keydown.enter.prevent="!$event.isComposing && pick(cursor)"
      />
      <div ref="results" class="matches">
        <template v-for="(item, i) in choices" :key="i">
          <small v-if="item.group !== choices[i - 1]?.group">{{
            item.group
          }}</small>
          <button
            :class="{ selected: i === cursor }"
            @mousemove="cursor = i"
            @click="pick(i)"
          >
            <component :is="item.icon" />{{ item.name }}
          </button>
        </template>
        <small v-if="!choices.length">没有匹配的操作或主机</small>
      </div>
    </div>
  </div>
  <div v-if="closing" class="veil" @click.self="closing = ''">
    <form
      @submit.prevent="
        close(closing, true);
        closing = '';
      "
    >
      <b>关闭 {{ tabs.find((t) => t.sid === closing)?.name }}？</b
      ><small>{{ tabs.find(t => t.sid === closing)?.closeWarning || "此标签的连接和正在进行的任务会中断。" }}</small>
      <div class="host-end">
        <button type="button" @click="closing = ''">取消</button
        ><button class="primary">关闭标签</button>
      </div>
    </form>
  </div>
  <ContextMenu v-if="popup" />
  <aside
    :inert="!!(panel || mode || settings || closing)"
    v-show="sidebar"
    :class="{ mac }"
  >
    <header data-tauri-drag-region>
      <template v-if="mac"><img class="brand" src="./icon.svg" alt="" />NestTerm</template>
      <span v-else>主机管理</span>
      <button
        title="收起侧栏"
        @click="toggle"
      >
        <PanelLeft />
      </button>
    </header>
    <div class="tree-top">
      <label class="search"
        ><Search /><input
          ref="search"
          v-model="q"
          placeholder="搜索主机、分组或标签" /><button v-if="q" @click="q = ''">
          <X /></button
      ></label>
      <div class="tree-label">
        我的主机 <small>{{ hosts.length }}</small><button
          :title="look.details ? '紧凑列表' : '显示主机地址'"
          @click="look.details = !look.details"
        >
          <ListCollapse v-if="look.details" /><List v-else /></button
        ><button
          title="仅显示收藏"
          :class="{ on: favorites }"
          @click="favorites = !favorites"
        >
          <Star :fill="favorites ? 'currentColor' : 'none'" /></button
        ><button v-if="paths.length" title="折叠或展开分组" @click="foldAll">
          <ChevronsDownUp /></button
        ><button class="add-icon" title="添加主机" @click="edit()">
          <Plus />
        </button>
      </div>
    </div>
    <div class="tree-body" :class="{ details: look.details }">
      <section
        v-for="{ g, list, label, count, closed, depth } in groups"
        :key="g"
        :style="{ marginLeft: Math.min(depth, 6) * 11 + 'px' }"
      >
        <button
          class="group"
          :title="g"
          :disabled="!!q.trim()"
          @click="folded.has(g) ? folded.delete(g) : folded.add(g)"
        >
          <ChevronRight v-if="closed" /><ChevronDown v-else /><Folder
            class="folder"
          /><span>{{ label }}</span
          ><small>{{ count }}</small>
        </button>
        <div
          class="row"
          v-for="h in list"
          v-memo="[
            h,
            h.name,
            h.user,
            h.host,
            h.port,
            h.favorite,
            h.jumpId,
            h.protocol,
            h.tags,
            h.device,
            look.details,
            primary?.id === h.id,
          ]"
          :key="h.id"
          :class="{ current: primary?.id === h.id }"
        >
          <button
            :title="hostTitle(h)"
            @contextmenu.prevent="hostMenu($event, h)"
            @click="open(h)"
          >
            <Star v-if="h.favorite" class="gold" fill="currentColor" /><Cable
              v-else-if="h.jumpId"
            /><SquareTerminal v-else class="host-symbol" /><span
              >{{ h.name
              }}<sub
                >{{ h.local ? h.localProgram || "系统默认 Shell" : h.protocol === "串口" ? h.device : h.user + "@" + h.host
                }}{{ h.tags ? " · " + h.tags : "" }}</sub
              ></span
            ></button
          ><button
            v-if="remoteHost(h)"
            title="SFTP 文件管理"
            @click="open(h, true)"
          >
            <FolderOpen :size="16" /></button
          ><button title="编辑主机" @click="edit(h)">
            <Pencil :size="14" />
          </button>
        </div>
      </section>
      <div class="tree-blank" v-if="!groups.length">
        <Server />
        <p>{{ hosts.length ? "没有匹配的主机" : "还没有保存的主机" }}</p>
        <button v-if="!hosts.length" @click="edit()"><Plus />添加主机</button>
      </div>
    </div>
    <div class="protocols"><button v-for="(p,i) in protocols" :key="p" :title="['VNC 远程桌面','FTP / FTPS 文件管理','S3 对象存储'][i]" @click="openRemote(p)"><component :is="[Monitor,FolderOpen,CloudIcon][i]"/>{{p}}</button></div>
    <button class="prefs" @click="settings = true">
      <Settings2 />偏好设置<small>v0.19.7</small>
    </button>
    <SidebarGrip />
  </aside>
  <main
    :inert="!!(panel || mode || settings || closing)"
    :class="{ compact: !sidebar && mac }"
  >
    <nav data-tauri-drag-region>
      <button v-if="!sidebar" title="显示侧栏" @click="toggle">
        <PanelLeft />
      </button>
      <div class="tab-strip" @wheel="scrollTabs" data-tauri-drag-region>
        <button
          class="home-tab"
          :class="{ on: !active }"
          title="起始页"
          @click="empty"
        >
          <Home /><span v-if="!tabs.length">起始页</span>
        </button>
        <button
          class="session-tab"
          @contextmenu.prevent="tabMenu($event, t)"
          draggable="true"
          @dragstart="
            dragged = t.sid;
            $event.dataTransfer?.setData('application/x-termnest-tab', 'move');
          "
          @dragend="dragged = ''"
          @dragover.prevent
          @drop.prevent="reorder(t.sid)"
          @mousedown.middle.prevent
          @auxclick.middle.prevent="close(t.sid)"
          :title="(t.local ? t.name : t.user + '@' + t.host) + ' · 拖动排序，中键关闭'"
          v-for="t in tabs"
          :key="t.sid"
          :class="{ on: active === t.sid, paired: ids.includes(t.sid) }"
          @click="selectTab(t.sid)"
        >
          <Monitor v-if="t.remoteKind==='VNC'"/><CloudIcon v-else-if="t.remoteKind==='S3'"/><FolderOpen v-else-if="t.files" class="folder" /><Terminal
            v-else
          /><span>{{ t.name }}</span
          ><i class="tab-light" v-if="live.has(t.sid)" title="已连接" /><X
            class="close"
            @click.stop="close(t.sid)"
          /></button
        ><button :title="plusLocal ? '本地终端' : '快速操作'" @click="newTab()">
          <Plus />
        </button>
      </div>
      <div class="actions" @wheel="scrollTabs" @contextmenu.prevent="settings = true">
        <button v-if="tabs.length > 1" title="所有标签页" @click="tabList">
          <ChevronDown />
        </button>
        <button
          v-if="primary?.files&&!primary.remoteKind"
          title="打开终端"
          @click="open(primary, !primary.files)"
        >
          <Terminal />
        </button>
        <button title="快速连接" @click="showQuick"><ArrowRight /></button>
        <template v-if="primary && !primary.files && !primary.locked">
          <button
            v-if="!primary.local"
            title="服务器监控"
            :class="{ on: watchId }"
            @click="tool('monitor')"
          >
            <Activity />
          </button>
          <button
            v-if="!primary.local"
            title="SFTP 侧栏"
            :class="{ on: docked }"
            @click="tool('dock')"
          >
            <PanelRight />
          </button>
          <button title="复制终端会话" @click="tool('duplicate')">
            <Copy />
          </button>
          <button
            v-if="secondary"
            title="交换分屏"
            @click="replacePane(active, secondary)"
          >
            <ArrowLeftRight />
          </button>
          <button
            :class="{ on: secondary && !vertical }"
            title="左右分屏 · Shift 点击嵌套 · 同向再点合并"
            @click="split(false, $event.shiftKey)"
          >
            <Columns2 :size="17" />
          </button>
          <button
            :class="{ on: secondary && vertical }"
            title="上下分屏 · Shift 点击嵌套 · 同向再点合并"
            @click="split(true, $event.shiftKey)"
          >
            <Rows2 :size="17" />
          </button>
          <select v-if="secondary" v-model="secondary" aria-label="副屏会话">
            <option
              v-for="t in tabs.filter(
                (x) =>
                  !x.files &&
                  x.sid !== active &&
                  (!ids.includes(x.sid) || x.sid === secondary),
              )"
              :value="t.sid"
              :key="t.sid"
            >
              {{ t.name }} · {{ tabs.indexOf(t) + 1 }}
            </option>
          </select>
        </template>
        <button
          :class="{
            recording: item.name === '命令宏' && (recording || playing),
          }"
          v-for="item in toolbar"
          :key="item.name"
          :title="item.name"
          @click="item.run()"
        >
          <component :is="item.icon" />
        </button>
      </div>
    </nav>
    <article v-if="!active">
      <div class="home-browser" @contextmenu.prevent>
        <WelcomeArt />
        <div class="home-search">
          <input ref="address" v-model="quick" aria-label="搜索主机或输入 SSH 地址"
            autofocus autocomplete="off" spellcheck="false"
            @input="quickError = ''" @keydown.enter="!$event.isComposing && quickConnect()"
            @keydown.esc="empty" />
          <button title="添加主机" @click="edit()"><FolderPlus /></button>
          <button :disabled="filtering" :title="rootClosed ? '全部展开' : '全部折叠'" @click="foldHome">
            <ChevronsDownUp />
          </button>
          <button v-if="previous" title="恢复上次工作区" @click="restore"><History /></button>
        </div>
        <p role="alert" v-if="restoreWarning || quickError">{{ quickError || restoreWarning }}</p>
        <div class="home-tree">
          <button :aria-expanded="filtering || !rootClosed" :disabled="filtering" @click="rootClosed = !rootClosed">
            <ChevronRight v-if="rootClosed && !filtering" /><ChevronDown v-else />
            <FolderOpen />我的主机
          </button>
          <template v-if="filtering || !rootClosed">
            <div v-for="{g, label, depth, closed, list} in homeGroups" :key="g"
              :style="{paddingLeft: Math.min(depth + 1, 10) * 18 + 'px'}">
              <button :aria-expanded="!closed" :disabled="filtering"
                @click="homeFolded.has(g) ? homeFolded.delete(g) : homeFolded.add(g)">
                <ChevronRight v-if="closed" /><ChevronDown v-else />
                <Folder v-if="closed" /><FolderOpen v-else />{{ label }}
              </button>
              <button v-for="host in list" :key="host.id" class="home-host"
                :title="hostTitle(host)"
                @contextmenu.prevent.stop="hostMenu($event, host)" @click="open(host)">
                <SquareTerminal /><span>{{ host.name }}</span>
              </button>
            </div>
            <small v-if="filtering && !homeGroups.length">没有匹配的主机</small>
          </template>
        </div>
      </div>
    </article>
    <div
      v-if="tabs.length"
      v-show="active"
      class="workspace"
      :class="{ vertical, hasDock: !!docked }"
    >
      <div class="stage" ref="stage">
        <template v-for="t in tabs" :key="t.sid">
          <div
            v-if="t.locked"
            v-show="active === t.sid || ids.includes(t.sid)"
            class="locked"
            :style="paneStyle(t.sid)"
          >
            <strong>{{ t.name }}</strong>
            <p>{{ t.locked }}</p>
            <button
              v-if="t.locked !== '正在恢复…'"
              @click="open(t, t.files, t.sid)"
            >
              重新登录
            </button>
          </div>
          <component
            v-else
            :is="t.remoteKind?Remote:t.files ? Files : Shell"
            v-show="t.files || active === t.sid || ids.includes(t.sid)"
            :inert="t.files && active !== t.sid && docked !== t.sid"
            :style="paneStyle(t.sid)"
            :class="{
              parked: t.files && active !== t.sid && docked !== t.sid,
              docked: docked === t.sid,
              focused: active === t.sid && !!secondary,
            }"
            @pointerdown.capture="ids.includes(t.sid) && (active = t.sid)"
            :compact="docked === t.sid"
            @expand="selectTab(t.sid)"
            @undock="dockId = ''"
            @close-warning="t.closeWarning = $event"
            :tab="t"
            @settings="settings = true"
            @commands="commandBar?.open('quick')"
            :primary="active === t.sid"
            :visible="
              active === t.sid || ids.includes(t.sid) || docked === t.sid
            "
            @login="open(t, t.files, t.sid)"
          />
        </template>
        <button
          v-for="bar in layout.bars"
          :key="bar.path"
          class="divider"
          :style="bar.style"
          :title="'拖动调整分屏 · 双击等分 ' + Math.round(bar.ratio) + '%'"
          @pointerdown="resize($event, bar)"
          @dblclick="bar.node.ratio = 50"
          @keydown.up.prevent="nudge(bar, -5)"
          @keydown.down.prevent="nudge(bar, 5)"
          @keydown.left.prevent="nudge(bar, -5)"
          @keydown.right.prevent="nudge(bar, 5)"
        ></button>
      </div>
    </div>
    <CommandBar
      ref="commandBar"
      :active="active"
      :order="tabs.map((t) => t.sid)"
    />
    <Vitals
      v-if="watchId && primary"
      :key="watchId"
      :id="watchId"
      :name="primary.name"
      @close="watchId = ''"
      @retry="
        watchId = '';
        tool('monitor');
      "
    />
    <footer>
      <button
        class="stop-macro"
        v-if="recording || playing"
        @click="
          interrupt(active);
          launch('命令宏');
        "
      >
        <CircleDot />{{ recording ? "停止录制" : "停止回放" }}
      </button>
      <button
        v-if="macroNotice"
        @click="
          macroNotice = '';
          launch('命令宏');
        "
      >
        {{ macroNotice }}
      </button>
      <button v-if="ruleWarning" @click="launch('关键词高亮')">
        {{ ruleWarning }}
      </button>
      <template v-if="primary && !primary.files && !primary.locked">
        <button title="打开快捷命令" @click="commandBar?.open('quick')">
          <Zap />快捷命令
        </button>
        <button title="打开同步输入" @click="commandBar?.open('sync')">
          <Radio />同步输入
        </button>
        <span class="sep"></span>
      </template>
      <span class="status-count"><Network />{{ tabs.length }} 个会话</span>
      <span class="status-count"><Server />{{ hosts.length }} 台主机</span>
      <span class="push"></span>
      <span v-if="primary?.remoteKind" class="status-host" :title="primary.name">{{primary.name}}</span>
      <template v-else-if="primary?.local">
        <Terminal /><span class="status-host" :title="primary.name">{{ primary.device || primary.name }}</span>
      </template>
      <template v-else-if="primary">
        <LockKeyhole />{{ primary.files ? "SFTP" : "SSH" }}
        <span class="sep"></span>
        <span class="status-host" :title="hostDescription(primary)">{{ hostDescription(primary) }}</span>
      </template>
      <template v-else
        ><button
          @click="
            settings = true;
            nextTick(() => (section = '键盘'));
          "
        >
          <Keyboard />快捷键
        </button></template
      >
    </footer>
  </main>
  <div
    v-if="settings"
    class="veil"
    @click.self="settings = false"
    @keydown.esc="settings = false"
  >
    <form
      class="preferences"
      role="dialog"
      aria-label="设置"
      aria-modal="true"
      @submit.prevent="settings = false"
    >
      <header>
        设置<button class="primary" aria-label="完成"><X /></button>
      </header>
      <div class="categories">
        <button
          v-for="[name, icon] in pages"
          type="button"
          :aria-pressed="section === name"
          @click="section = name"
        >
          <component :is="icon" />{{ name }}
        </button>
      </div>
      <div class="settings-content" :key="section">
        <section v-if="section === '外观'" class="look">
          <label
            >显示模式
            <div class="scheme">
              <button
                v-for="[id, label] in [
                  ['system', '跟随系统'],
                  ['light', '浅色'],
                  ['dark', '深色'],
                  ['custom', '自选主题'],
                ]"
                :class="{ picked: look.mode === id }"
                type="button"
                @click="look.mode = id"
              >
                {{ label }}
              </button>
            </div>
          </label>
          <label
            >应用主题<span class="select-wrap"
              ><select
                :value="current"
                @change="choose(($event.target as HTMLSelectElement).value)"
              >
                <option v-for="n in names" :key="n">{{ n }}</option></select
              ><ChevronDown /></span
          ></label>

          <hr />
          <label
            >界面字体<span class="select-wrap"
              ><select v-model="look.ui">
                <option value="rounded">圆润</option>
                <option value="system">系统默认</option>
                <option value="serif">宋体</option>
                <option value="custom">指定本机字体</option></select
              ><ChevronDown /></span
          ></label>
          <label v-if="look.ui === 'custom'"
            >字体名称<input
              v-model.trim="look.family"
              placeholder="例如 PingFang SC" /></label
          ><label
            >文字粗细<span class="select-wrap"
              ><select v-model.number="look.weight">
                <option :value="400">常规</option>
                <option :value="500">中等</option>
                <option :value="600">半粗</option></select
              ><ChevronDown /></span
          ></label>
          <hr />
          <label
            >界面字号
            <span class="select-wrap"
              ><select v-model.number="look.interfaceSize">
                <option v-for="size in [12, 13, 14, 15, 16]" :value="size">
                  {{ size }} px
                </option></select
              ><ChevronDown /></span
          ></label>
          <Wallpaper />
          <div class="custom-toolbar">
            <span>顶栏工具</span>
            <div>
              <button
                type="button"
                v-for="t in sortedTools"
                :key="t.name"
                @keydown.left.prevent="moveTool(t.name, -1)"
                @keydown.right.prevent="moveTool(t.name, 1)"
                :aria-pressed="!hiddenTools.includes(t.name)"
                :title="
                  (hiddenTools.includes(t.name) ? '显示' : '隐藏') + t.name
                "
                @click="
                  !['全局搜索', '偏好设置'].includes(t.name) &&
                  toggleTool(t.name)
                "
              >
                <component :is="t.icon" />
              </button>
            </div>
          </div>
          <small
            >点击图标切换显示，聚焦后按左右键排序。搜索与设置始终可用。</small
          >
          <button
            type="button"
            class="reset-look"
            @click="
              hiddenTools = [];
              toolOrder = [];
              Object.assign(look, {
                mode: defaults.mode,
                name: defaults.name,
                ui: defaults.ui,
                interfaceSize: 13,
                wall: 'none',
                wallTerminal: defaults.wallTerminal,
                darkTerminalWallpaper: defaults.darkTerminalWallpaper,
                fit: 'cover',
                opacity: 26,
                weight: defaults.weight,
              });
            "
          >
            恢复默认外观
          </button>
        </section>
        <section v-else-if="section === '终端'">
          <div class="look">
            <label
              >本机字体<span class="select-wrap"
                ><select v-model="look.font">
                  <option v-for="n in fonts" :key="n">{{ n }}</option></select
                ><ChevronDown /></span
            ></label>
            <label
              >字号<span class="select-wrap"
                ><select v-model="look.size">
                  <option v-for="n in 23" :value="n + 9">
                    {{ n + 9 }} px
                  </option></select
                ><ChevronDown /></span
            ></label>
            <label
              >行高<span class="select-wrap"
                ><select v-model="look.height">
                  <option
                    v-for="v in [1, 1.1, 1.2, 1.3, 1.4, 1.5, 1.6]"
                    :value="v"
                  >
                    {{ v }}
                  </option></select
                ><ChevronDown /></span
            ></label>
          </div>
          <div
            class="preview"
            :style="{
              background: options.theme.background,
              color: options.theme.foreground,
              fontFamily: options.fontFamily,
              fontSize: look.size + 'px',
              lineHeight: look.height,
            }"
          >
            <span :style="{ color: options.theme.green }">dev@nest</span>&nbsp;
            <span :style="{ color: options.theme.blue }">~/src</span> $ ls<br />
            <span :style="{ color: options.theme.cyan }">docs/</span> README.md
            <div>
              <i
                v-for="key in [
                  'red',
                  'yellow',
                  'green',
                  'cyan',
                  'blue',
                  'magenta',
                ] as const"
                :style="{ background: options.theme[key] }"
              />
            </div>
          </div>
          <div class="fallback">
            <small>未安装的字体将回退到系统等宽字体</small
            ><button
              type="button"
              @click="
                Object.assign(look, {
                  font: defaults.font,
                  size: defaults.size,
                  height: defaults.height,
                })
              "
            >
              恢复默认
            </button>
          </div>
        </section>
        <section v-else-if="section === '会话'">
          <label class="choice"
            ><input
              type="checkbox"
              v-model="plusLocal"
            />点击标签栏「+」直接打开本地终端</label
          ><small>关闭时显示快速操作。始终可从顶栏放大镜打开全局搜索。</small>
          <label class="choice"
            ><input
              type="checkbox"
              v-model="confirmClose"
            />关闭标签前确认</label
          >
          <label class="choice"
            ><input
              type="checkbox"
              v-model="autoRestore"
            />启动时恢复工作区并继续传输</label
          >
          <small
            >仅自动连接已保存凭据或使用无口令私钥的主机。其他标签需重新登录。</small
          >
        </section>
        <section v-else-if="section === 'SFTP'">
          <label class="choice"
            ><input
              type="checkbox"
              v-model="resumeDefault"
            />新打开的文件会话默认启用断点续传</label
          ><small
            >请仅对来源一致的文件续传。可以在主机配置中指定初始远程目录。</small
          >
        </section>
        <section v-else-if="section === '同步'">
          <Cloud :passwords="passwordHooks" :reconcile="syncAddresses" :addresses="addresses" :merge="mergeHosts">
            <button type="button" @click="exportList"><ArrowRight />导出</button>
            <button type="button" :disabled="importing" @click="migrationPicker?.click()"><FolderOpen />导入</button>
          </Cloud>
          <input ref="migrationPicker" hidden type="file" accept=".json,.csv" aria-label="导入地址簿" @change="chooseMigration" />
          <template v-if="migrationFile">
            <b>{{ migrationFile.name }}</b>
            <input v-model="migrationPassword" type="password" autocomplete="off" :disabled="importing"
              placeholder="Termora 导出密码（未加密请留空）" @keydown.enter.prevent="importTermora" />
            <label v-if="!migrationFile.name.toLowerCase().endsWith('.csv')" class="choice"><input type="checkbox" v-model="withPasswords" :disabled="importing" />
              加密导入 SSH 私钥，将密码和私钥口令保存到{{ vaultName }}</label>
            <small>仅导入可信文件。已有凭据不会覆盖。密钥登录需在 Termora 导出时同时勾选「我的主机」和「我的密钥」。首次连接仍需核对指纹。</small>
            <div class="tools-row">
              <button type="button" :disabled="importing" @click="migrationFile=undefined; migrationPassword=''">取消</button>
              <button type="button" class="primary" :disabled="importing" @click="importTermora">{{ importing ? "正在导入…" : withPasswords ? "导入并保存凭据" : "仅导入地址" }}</button>
            </div>
          </template>
          <small v-if="syncMsg" role="status">{{ syncMsg }}</small>
        </section>
        <section v-else-if="section === '安全'">
          <b>主机指纹与{{vaultName}}</b>
          <div v-if="mac" class="vault-info">
            <b>{{fixedCredentialHelper?"本机固定签名 · 钥匙串助手":"当前应用签名 · 系统钥匙串"}}</b>
            <small>{{fixedCredentialHelper?"首次使用旧凭据时，macOS 可能要求单独授权。请核对请求方后再选择是否始终允许。":"更换应用签名后，系统可能重新请求授权。"}}</small>
          </div>
          <input v-model="securityQuery" type="search" placeholder="筛选主机、分组、地址或用户名"/>
          <small v-if="!securityHosts.length">没有匹配的 SSH 或 SFTP 主机</small>
          <div class="credential-line" v-for="h in securityHosts" :key="h.id">
            <b>{{ h.name }}</b><small>{{h.interactive?"交互认证":h.stored?"已保存凭据":h.keyPath?"私钥":"手动输入"}} · {{ profile(h).pin || "未验证" }}</small
            ><button
              type="button"
              @click="
                settings = false;
                edit(h);
              "
            >
              {{h.stored?"管理已保存凭据":"配置认证"}}
            </button>
          </div>
        </section>
        <section v-else-if="section === '关于'">
          <b>NestTerm 0.19.7</b
          ><small>Tauri 2 · Vue 3 · xterm.js · libssh2 · portable-pty</small
          ><small
            >本地终端使用系统默认 Shell。工作区恢复不会自动启动本地进程。</small
          >
        </section>
        <section v-else class="key-list">
          <label class="hint" v-for="(label, id) in bindings"
            >{{ label
            }}<span
              ><kbd>{{ mod }}</kbd>
              <select
                :aria-label="label"
                :value="keyMap[id]"
                @change="
                  bindKey(id, ($event.target as HTMLSelectElement).value)
                "
              >
                <option v-for="v in allowedKeys" :value="v">
                  {{ v.toUpperCase() }}
                </option>
              </select></span
            ></label
          ><button
            type="button"
            @click="
              keyMap = Object.fromEntries(defaultsKeys.map((k) => [k, k]))
            "
          >
            恢复默认快捷键
          </button>
          <details>
            <summary>导入与导出快捷键</summary>
            <textarea
              aria-label="快捷键 JSON"
              v-model="mappingText"
              placeholder="粘贴快捷键 JSON"
            />
            <div class="tools-row">
              <button
                type="button"
                @click="
                  mappingText = JSON.stringify(keyMap);
                  mappingStatus = '复制上方内容以备份';
                "
              >
                导出</button
              ><button type="button" @click="importBindings">导入</button
              ><small>{{ mappingStatus }}</small>
            </div>
          </details>
          <div
            class="hint"
            v-for="[label, keys] in [
              ['快捷命令', mac ? '⌘ ⇧ P' : 'Ctrl ⇧ P'],

              ['切换标签', mod + ' 1–9'],
              ['终端搜索', mac ? '⌘ F' : 'Ctrl ⇧ F'],
              ['反向制表', 'Shift Tab'],
              ['复制与粘贴', 'Ctrl Shift C / V'],
            ]"
            :key="label"
          >
            {{ label }}<kbd>{{ keys }}</kbd>
          </div>
        </section>
      </div>
    </form>
  </div>
  <div v-if="question" class="veil challenge" style="z-index: 50">
    <form @submit.prevent="answerChallenge()">
      <header>交互验证 · {{ draft.host }}</header>
      <small>{{ question.instructions }}</small><label
        v-for="(p, i) in question.prompts"
        >{{ p
        }}<input
          type="password"
          autocomplete="off"
          v-model="question.answers[i]"
      /></label>
      <div class="host-end">
        <button type="button" @click="answerChallenge(true)">取消</button
        ><button class="primary">继续</button>
      </div>
    </form>
  </div>
  <div v-if="(draft.stored||draft.keyPath)&&!draft.interactive&&['正在验证主机','正在连接'].includes(mode)" class="connection-progress" role="status">
    <Terminal/> {{mode}} · {{draft.name||draft.host}}
    <button v-if="!busy" @click="cancel">取消</button>
  </div>
  <div v-else-if="mode" class="veil" @keydown.esc="!busy && cancel()">
    <form
      :class="{ 'host-edit': mode === '编辑' }"
      @submit.prevent="
        mode === '重命名' ? renameHost() : mode === '编辑' ? update('save',storeOnSave) : mode === '登录' && login()
      "
    >
      <fieldset :disabled="busy">
        <header>
          {{
            mode === "编辑"
              ? draft.id
                ? "编辑主机"
                : "新建主机"
              : mode === "登录" && action === "monitor"
                ? "登录 · Linux 监控"
                : mode
          }}<button type="button" @click="cancel"><X /></button>
        </header>
        <p v-if="error" role="alert">{{ error }}</p>
        <template v-if="mode==='重命名'">
          <label>主机名称<input id="rename-host" required maxlength="128" v-model="draft.name"/></label>
          <button class="primary">保存名称</button>
        </template>
        <template v-else-if="mode === '编辑'">
          <div class="host-layout">
            <div class="categories">
              <button
                type="button"
                v-for="[name, icon] in hostPages.filter(([label]) => remoteHost(draft) || label === '属性' || label === '终端' || label === draft.protocol)"
                :aria-pressed="pane === name"
                @click="pane = name"
              >
                <component :is="icon" />{{ name }}
              </button>
            </div>
            <div class="host-page">
              <template v-if="pane === '属性'">
                <label
                  >名称<input
                    v-model.trim="draft.name"
                    placeholder="默认使用主机地址"
                /></label>
                <label
                  >协议<select v-model="draft.protocol" @change="changeProtocol">
                    <option>SSH</option>
                    <option>本地终端</option>
                    <option>SFTP</option>
                    <option>串口</option>
                  </select></label
                >
                <button v-if="localEditor" type="button" @click="pane='终端'">
                  {{ draft.localProgram || "系统默认 Shell" }} ›
                </button>
                <button
                  v-else-if="draft.protocol === '串口'"
                  type="button"
                  @click="pane = '串口'"
                >
                  {{ draft.device || "选择串口设备" }} ›</button
                ><template v-else>
                  <label
                    >主机<span class="host-line"
                      ><input
                        v-model.trim="draft.host"
                        placeholder="主机名或 IP" />端口<input
                        type="number"
                        min="1"
                        max="65535"
                        v-model.number="draft.port" /></span
                  ></label>
                  <label
                    >用户名<input v-model.trim="draft.user" autocomplete="off"
                  /></label>
                  <label
                    >认证类型<select v-model="method">
                      <option value="password">密码</option>
                      <option value="key">SSH 私钥</option>
                      <option value="interactive">键盘交互 · 多轮验证</option>
                    </select></label
                  >
                  <label v-if="keyMode"
                    >私钥路径<input
                      list="known-paths"
                      v-model.trim="draft.keyPath"
                      placeholder="私钥文件绝对路径"
                  /></label>
                  <label v-if="!draft.interactive"
                    >{{ keyMode ? "密钥口令" : "密码"
                    }}<span class="host-line"
                      ><input
                        autocomplete="new-password"
                        :type="reveal ? 'text' : 'password'"
                        v-model="password"
                        :placeholder="
                          draft.stored
                            ? '留空使用匹配的钥匙串凭据'
                            : '填写后可验证并保存到系统凭据库'
                        " /><button
                        type="button"
                        title="显示或隐藏密码"
                        @click="reveal = !reveal"
                      >
                        <EyeOff v-if="reveal" /><Eye v-else /></button></span
                  ></label>
                  <small v-if="storeOnSave" class="save-hint">验证成功后安全保存，后续 SSH 与 SFTP 直接连接。仅测试请使用「测试连接」。</small>
                  </template
                ><label
                  >分组<input
                    v-model.trim="draft.group"
                    list="groups"
                    placeholder="生产 / 华东"
                /></label>
                <label
                  >标签<input
                    v-model.trim="draft.tags"
                    placeholder="多个标签以逗号分隔" /></label
                ><datalist id="known-paths">
                  <option v-for="path in knownPaths" :value="path" /></datalist
                ><datalist id="groups">
                  <option v-for="g in paths" :key="g.g">{{ g.g }}</option>
                </datalist>
                <label>备注<textarea v-model="draft.note" rows="4" /></label>
                <div class="host-options">
                  <button
                    type="button"
                    @click="draft.favorite = !draft.favorite"
                  >
                    <Star :fill="draft.favorite ? 'currentColor' : 'none'" />{{
                      draft.favorite ? "取消收藏" : "收藏主机"
                    }}
                  </button>
                  <small v-if="draft.stored && draft.importedKey">清除凭据后需要从原始文件重新导入密钥。</small>
                  <button
                    v-if="draft.stored"
                    type="button"
                    @click="update('forget')"
                  >
                    清除凭据
                  </button>
                  <button
                    v-if="draft.id"
                    type="button"
                    @click="
                      password = '';
                      mode = '确认删除';
                    "
                  >
                    删除主机
                  </button>
                  <button
                    v-if="draft.id"
                    type="button"
                    @click="copyHost(draft)"
                  >
                    <Copy />复制配置
                  </button>
                </div>
              </template>
              <template v-else-if="pane === '代理'"
                ><label
                  >代理类型<select v-model="draft.socks">
                    <option :value="false">HTTP CONNECT</option>
                    <option :value="true">SOCKS5</option>
                  </select></label
                ><label
                  >代理地址<input
                    v-model.trim="draft.proxyHost"
                    placeholder="留空直连" /></label
                ><label
                  >端口<input
                    type="number"
                    min="1"
                    max="65535"
                    v-model.number="draft.proxyPort" /></label
                ><label
                  >用户名<input
                    autocomplete="off"
                    v-model.trim="draft.proxyUser"
                    placeholder="留空不认证" /></label
                ><template v-if="draft.proxyUser"
                  ><label
                    >代理密码<input
                      type="password"
                      v-model="proxyPassword"
                      autocomplete="new-password"
                      placeholder="已保存时留空"
                  /></label>
                  <small
                    >代理认证使用明文代理链路，请仅在可信网络使用。凭据按代理地址、端口和用户名共享。</small
                  >
                  <div class="tools-row">
                    <button
                      type="button"
                      :disabled="!proxyPassword || busy"
                      @click="proxySecret(false)"
                    >
                      存入钥匙串</button
                    ><button
                      type="button"
                      :disabled="busy"
                      @click="proxySecret(true)"
                    >
                      删除代理凭据
                    </button>
                  </div></template
                >
                <small>代理与跳板机不能同时使用。</small></template
              >
              <template v-else-if="pane === '串口'"
                ><label
                  >设备<select
                    v-model="draft.device"
                    @change="draft.protocol = '串口'; changeProtocol()"
                  >
                    <option value="">选择后使用串口协议</option>
                    <option v-for="p in ports">{{ p }}</option>
                  </select></label
                ><label
                  >波特率<select v-model="draft.baud">
                    <option
                      v-for="n in [
                        9600, 19200, 38400, 57600, 115200, 230400, 460800,
                        921600,
                      ]"
                      :value="n"
                    >
                      {{ n }}
                    </option>
                  </select></label
                ><label
                  >数据位<select v-model="draft.bits">
                    <option v-for="b in [5, 6, 7, 8]" :value="b">
                      {{ b }}
                    </option>
                  </select></label
                ><label
                  >停止位<select v-model="draft.stops">
                    <option :value="1">1</option>
                    <option :value="2">2</option>
                  </select></label
                ><label
                  >校验<select v-model="draft.parity">
                    <option value="none">无</option>
                    <option value="even">偶校验</option>
                    <option value="odd">奇校验</option>
                  </select></label
                ><label
                  >流控<select v-model="draft.flow">
                    <option value="none">无</option>
                    <option value="soft">XON/XOFF</option>
                    <option value="hard">RTS/CTS</option>
                  </select></label
                ><button type="button" @click="refreshPorts">刷新设备</button
                ><small>测试会短暂打开设备，可能触发设备复位。</small></template
              >
              <template v-else-if="pane === '跳板机'">
                <label
                  >SSH 跳板机<select v-model="draft.jumpId">
                    <option value="">直接连接</option>
                    <option
                      v-for="g in hosts.filter(chainAllowed)"
                      :value="g.id"
                    >
                      {{ g.name }} · {{ g.user }}@{{ g.host }}
                    </option>
                  </select></label
                ><small
                  >按顺序验证每一跳并保存凭据或配置无口令私钥，最多五跳。</small
                >
              </template>
              <template v-else-if="pane === '隧道'"
                ><label>目标地址<input v-model.trim="draft.target" /></label
                ><label
                  >目标端口<input
                    type="number"
                    min="1"
                    max="65535"
                    v-model.number="draft.targetPort" /></label
                ><small>登录后在终端的端口转发面板中手动启动。</small></template
              >
              <template v-else-if="pane === '终端'">
                <label>会话类型<select v-model="draft.protocol" @change="changeProtocol">
                  <option>本地终端</option><option>SSH</option><option>SFTP</option><option>串口</option>
                </select></label>
                <label
                  >回滚行数<select v-model="draft.historyLines">
                    <option v-for="n in [1000, 5000, 10000, 20000]" :value="n">
                      {{ n }}
                    </option>
                  </select></label
                >
                <template v-if="localEditor">
                  <label>启动程序<input v-model.trim="draft.localProgram" placeholder="例如 pwsh.exe 或 /bin/zsh" /></label>
                  <small>留空使用系统默认 Shell。只填程序名称或完整路径，不带参数。无需 SSH 账号和密码。</small>
                </template>
                <small v-else-if="draft.protocol === '串口'">在「串口」中设置设备和波特率，无需 SSH 认证。</small>
                <template v-else>
                <label
                  >保活间隔<input
                    type="number"
                    min="5"
                    max="600"
                    v-model.number="draft.heartbeat"
                /></label>
                <label
                  >环境变量<textarea
                    rows="4"
                    placeholder="每行 KEY=value"
                    v-model="draft.env"
                  />
                </label>
                <label
                  >启动命令<input
                    v-model="draft.startup"
                    placeholder="例如 cd ~/app"
                /></label>
                <div class="login-steps">
                  <button
                    type="button"
                    :disabled="draft.steps.length >= 16"
                    @click="
                      draft.steps.push({
                        expect: '',
                        send: '',
                        regex: false,
                        sensitive: true,
                      })
                    "
                  >
                    <Plus />登录自动应答
                  </button>
                  <div v-for="(r, i) in draft.steps" :key="i" class="tools-row">
                    <input
                      v-model="r.expect"
                      maxlength="128"
                      placeholder="等待提示"
                    />
                    <input
                      v-model="r.send"
                      maxlength="512"
                      placeholder="应答并回车"
                    />
                    <button
                      title="正则"
                      :aria-pressed="r.regex"
                      type="button"
                      @click="r.regex = !r.regex"
                    >
                      .*
                    </button>
                    <button
                      title="区分大小写"
                      :aria-pressed="r.sensitive"
                      type="button"
                      @click="r.sensitive = !r.sensitive"
                    >
                      Aa
                    </button>
                    <button
                      type="button"
                      title="删除步骤"
                      @click="draft.steps.splice(i, 1)"
                    >
                      <X />
                    </button>
                  </div>
                  <small v-if="draft.steps.length"
                    >认证后依次匹配，每步等待 60
                    秒。手动输入即停止。脚本明文保存，切勿填入凭据。</small
                  >
                </div>
                <small
                  >保活单位为秒。环境变量需服务端允许。首次手动打开 SSH
                  终端时执行启动命令，恢复和自动重连不会重放。请勿填写密码。</small>
                </template>
              </template>
              <label v-else
                >远程目录<input
                  v-model.trim="draft.remoteDir"
                  placeholder="默认使用上次目录或主目录"
              /></label>
            </div>
          </div>
          <div class="host-end">
            <span v-if="challenge">请核对主机指纹 {{ challenge }}</span
            ><span v-else>{{ tested }}</span>
            <button type="button" @click="cancel">取消</button
            ><button v-if="!localEditor" type="button" @click="testConnection">
              {{ challenge ? "信任并测试" : "测试连接" }}</button
            ><button class="primary" :class="{'save-credential':storeOnSave}">{{storeOnSave?(challenge?'信任并验证保存':'验证并保存凭据'):'确认'}}</button>
          </div>
        </template>
        <template v-else>
          <strong
            >{{ fileMode ? "SFTP · " : "" }}{{ draft.user }}@{{ draft.host }} ·
            {{ draft.port }}</strong
          >
          <button
            v-if="mode === '确认删除'"
            type="button"
            @click="update('delete')"
          >
            确认删除此主机
          </button>

          <template v-if="mode === '首次连接'"
            ><p>请通过可信渠道核对服务器指纹</p>
            <code>{{ fp }}</code><button
              class="primary"
              type="button"
              @click="
                trust();
                verifiedLogin();
              "
            >
              已核对，信任此密钥
            </button></template
          >
          <template v-if="mode === '登录'">
            <label
              class="choice"
              v-if="
                draft.id.startsWith('quick-') &&
                !hosts.some((x) => x.id === draft.id)
              "
              ><input
                type="checkbox"
                @change="saveQuick = !saveQuick"
                :disabled="remember"
                :checked="saveQuick || remember"
              />保存到我的主机</label
            >
            <small v-if="draft.interactive"
              >根据服务器提示完成验证。回复仅用于本次连接，断线后需重新验证。</small
            ><template v-else>
              <small v-if="draft.keyPath">私钥 {{ draft.keyPath }}</small>
              <label v-if="draft.stored" class="choice"
                ><input
                  type="checkbox"
                  v-model="useStored"
                  @change="password = ''"
                />使用{{vaultName}}中的凭据</label
              >
              <template v-if="!useStored">
                <label
                  >{{ draft.keyPath ? "私钥口令（无口令可留空）" : "密码"
                  }}<input
                    :required="!draft.keyPath || remember"
                    type="password"
                    autocomplete="off"
                    v-model="password"
                /></label>
                <label class="choice"
                  ><input type="checkbox" v-model="remember" />{{
                    draft.stored ? "更新" : "保存到"
                  }}{{vaultName}} · SSH 与 SFTP 共用</label
                >
              </template> </template
            ><button class="primary">
              <KeyRound :size="16" />{{ busy ? "正在认证…" : "连接" }}
            </button>
          </template></template
        >
      </fieldset>
    </form>
  </div>
</template>
