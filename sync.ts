import type { Options } from "./preferences";
import { ref, watch, effectScope } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { decode, combine, type Snapshot } from "./mirror";

export const automatic = ref(false),
  syncStatus = ref(""),
  syncing = ref(false);
export const passwordChange = ref(0);
export const keyChange = ref(0);
export const lastSync = ref(localStorage.lastWebdavSync || "");
export const lastAccount = ref(localStorage.lastWebdavAccount || "");
export function completed(url: string, user: string) {
  lastAccount.value = JSON.stringify([url, user]);
  localStorage.lastWebdavAccount = lastAccount.value;
  lastSync.value = new Date().toLocaleString();
  localStorage.lastWebdavSync = lastSync.value;
}

export interface Range extends Options {
  keys?: boolean;
  hosts: boolean;
  rules: boolean;
}
export function metadata(range: Range) {
  return (
    range.hosts ||
    range.rules ||
    range.macros ||
    range.keyboard ||
    range.snippets
  );
}
export function selectRange(
  data: Snapshot,
  range: Range,
  fallback?: Snapshot,
): Snapshot {
  const selected: Snapshot = {
    version: 1,
    hosts: range.hosts ? data.hosts : (fallback?.hosts ?? []),
    rules: range.rules ? data.rules : (fallback?.rules ?? []),
  };
  const macros = (range.macros ? data : fallback)?.macros;
  const keyboard = (range.keyboard ? data : fallback)?.keyboard;
  const snippets = (range.snippets ? data : fallback)?.snippets;
  if (macros) selected.macros = macros;
  if (keyboard) selected.keyboard = keyboard;
  if (snippets) selected.snippets = snippets;
  return selected;
}
export interface PasswordTarget {
  profile: {
    id: string;
    host: string;
    port: number;
    user: string;
    pin: string;
    keyPath: string;
  };
  stored: boolean;
}
export interface PasswordHooks {
  targets: () => PasswordTarget[];
  restored: (profiles: PasswordTarget[]) => void;
}
export type Decisions = Record<string, { side: string; version: string }>;
type Credentials = {
  url: string;
  user: string;
  token: string;
  etag: string;
};
export async function syncKeys({ url, user, token }: Credentials) {
  const [sent, received] = await invoke<[number, number]>("sync_keys", {
    url,
    user,
    token,
  });
  return "密钥已上传 " + sent + " 个，已接收 " + received + " 个";
}
export async function syncPasswords(
  auth: Credentials,
  hooks: PasswordHooks,
  choices: Decisions = {},
) {
  const key = "password-versions:" + JSON.stringify([auth.url, auth.user]);
  const previous: Record<string, string> = JSON.parse(
    localStorage.getItem(key) || "{}",
  );
  const targets = hooks.targets().map((t) => ({
    ...t,
    previous: previous[t.profile.id],
    choice: choices[t.profile.id],
  }));
  if (!targets.length)
    return { message: "没有可同步的密码主机", conflicts: [] };
  const result = await invoke<{
    restored: string[];
    uploaded: number;
    versions: Record<string, string>;
    conflicts: Record<string, string>;
  }>("sync_passwords", {
    url: auth.url,
    user: auth.user,
    token: auth.token,
    targets,
  });
  const conflicts = targets.flatMap(({ profile: p }) =>
    result.conflicts[p.id]
      ? [
          {
            id: p.id,
            label: p.user + "@" + p.host + ":" + p.port,
            version: result.conflicts[p.id],
          },
        ]
      : [],
  );
  if (conflicts.length)
    return { message: "密码有冲突，请选择保留版本后再次同步", conflicts };
  hooks.restored(targets.filter((t) => result.restored.includes(t.profile.id)));
  localStorage.setItem(key, JSON.stringify(result.versions));
  return {
    message:
      "密码已上传 " +
      result.uploaded +
      " 个，已接收 " +
      result.restored.length +
      " 个",
    conflicts,
  };
}
let cleanup: () => void = () => {};
export let syncNow = async () => {};
export function stopSync(message = "已停止自动同步") {
  cleanup();
  cleanup = () => {};
  syncNow = async () => {};
  automatic.value = syncing.value = false;
  syncStatus.value = message;
}
export function startSync(
  credentials: Credentials,
  snapshot: () => string,
  mirror?: {
    checkpoint?: (raw: string) => void;
    base: string;
    remove: boolean;
    apply: (data: Snapshot) => void;
    range?: Range;
    passwords?: PasswordHooks;
    onChange?: boolean;
  },
) {
  stopSync("");
  let base = mirror ? decode(mirror.base) : null;
  const scope = effectScope(true);
  const range = mirror?.range ?? { hosts: true, rules: true };
  let writing = false,
    dirty = false,
    disposed = false,
    timer = 0;
  automatic.value = true;
  syncStatus.value = "已启用变动同步";
  const watched = () =>
    [
      snapshot(),
      mirror?.passwords ? passwordChange.value : 0,
      range.keys ? keyChange.value : 0,
    ].join("|");
  let applied = "";
  const schedule = () => {
    if (disposed) return;
    dirty = true;
    clearTimeout(timer);
    timer = window.setTimeout(send, 2500);
  };
  async function send() {
    if (writing || disposed) return;
    clearTimeout(timer);
    writing = syncing.value = true;
    dirty = false;
    try {
      let payload = snapshot(),
        changed = !!metadata(range);
      if (mirror && base && changed) {
        const result = await invoke<{ etag: string; data: string }>(
          "cloud_sync",
          { ...credentials, secret: "", service: "webdav", upload: null },
        );
        if (disposed) return;
        const remote = decode(result.data);
        const local = decode(snapshot());
        const next = combine(
          selectRange(base, range),
          selectRange(local, range),
          selectRange(remote, range),
          mirror.remove,
        );
        if (
          JSON.stringify(next) !== JSON.stringify(selectRange(local, range))
        ) {
          mirror.apply(next);
          applied = watched();
        }
        credentials.etag = result.etag;
        payload = JSON.stringify(selectRange(next, range, remote));
        changed = payload !== JSON.stringify(remote);
      }
      if (changed) {
        if (mirror && !/^"[^"]+"$/.test(credentials.etag))
          throw Error("缺少强 ETag，未覆盖远端");
        const r = await invoke<{ etag: string }>("cloud_sync", {
          ...credentials,
          secret: "",
          service: "webdav",
          upload: payload,
        });
        if (disposed) return;
        if (!/^"[^"]+"$/.test(r.etag)) throw Error("服务未返回强 ETag");
        credentials.etag = r.etag;
      }
      if (mirror && metadata(range)) {
        base = decode(payload);
        mirror.checkpoint?.(payload);
      }
      let detail = "";
      if (mirror?.passwords) {
        const report = await syncPasswords(credentials, mirror.passwords);
        if (disposed) return;
        if (report.conflicts.length)
          throw Error("密码冲突，请手动同步并选择保留版本");
        detail = " · " + report.message;
      }
      if (range.keys) {
        detail += " · " + (await syncKeys(credentials));
        if (disposed) return;
      }
      completed(credentials.url, credentials.user);
      syncStatus.value = "同步完成" + detail;
    } catch (e) {
      if (!disposed) stopSync("自动同步已暂停 · " + String(e));
    } finally {
      writing = false;
      if (!disposed) syncing.value = false;
      if (dirty && !disposed) schedule();
    }
  }
  syncNow = send;
  scope.run(() =>
    watch(watched, (value) => {
      // A remote merge updates the same reactive lists. Do not echo it back.
      const fromRemote = value === applied;
      applied = "";
      if (!fromRemote) schedule();
    }),
  );
  const poll = mirror && !mirror.onChange ? window.setInterval(send, 60000) : 0;
  cleanup = () => {
    clearInterval(poll);
    disposed = true;
    scope.stop();
    clearTimeout(timer);
    credentials.token = "";
  };
  if (!mirror?.onChange) schedule();
}
