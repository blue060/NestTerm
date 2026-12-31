import { ref, watch, effectScope } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { decode, combine, type Snapshot } from "./mirror";
export const automatic = ref(false),
  syncStatus = ref("");
let cleanup: () => void = () => {};
export function stopSync(message = "已停止自动同步") {
  cleanup();
  cleanup = () => {};
  automatic.value = false;
  syncStatus.value = message;
}
export function startSync(
  credentials: {
    url: string;
    user: string;
    token: string;
    secret: string;
    etag: string;
  },
  snapshot: () => string,
  mirror?: {
    checkpoint?: (raw: string) => void;
    base: string;
    remove: boolean;
    apply: (data: Snapshot) => void;
  },
) {
  stopSync("");
  let base = mirror ? decode(mirror.base) : null;
  const scope = effectScope(true);
  let writing = false,
    dirty = false,
    disposed = false,
    timer = 0;
  automatic.value = true;
  syncStatus.value = "本次运行已启用自动同步";
  const schedule = () => {
    dirty = true;
    clearTimeout(timer);
    timer = window.setTimeout(send, 2500);
  };
  async function send() {
    if (writing || disposed) return;
    writing = true;
    dirty = false;
    try {
      let payload = snapshot();
      if (mirror && base) {
        const result = await invoke<{ etag: string; data: string }>(
          "cloud_sync",
          { ...credentials, service: "webdav", upload: null },
        );
        if (disposed) return;
        if (!/^"[^"]+"$/.test(result.etag)) throw Error("缺少强 ETag");
        const remote = decode(result.data);
        const local = decode(snapshot());
        const next = combine(base, local, remote, mirror.remove);
        if (JSON.stringify(next) !== JSON.stringify(local)) mirror.apply(next);
        credentials.etag = result.etag;
        base = remote;
        payload = JSON.stringify(next);
        if (payload === JSON.stringify(remote)) {
          mirror.checkpoint?.(payload);
          syncStatus.value = "已检查远端 " + new Date().toLocaleTimeString();
          return;
        }
      }
      const r = await invoke<{ etag: string }>("cloud_sync", {
        ...credentials,
        service: "webdav",
        upload: payload,
      });
      if (disposed) return;
      if (!/^"[^"]+"$/.test(r.etag)) throw Error("服务未返回强 ETag");
      credentials.etag = r.etag;
      if (mirror) {
        base = decode(payload);
        mirror.checkpoint?.(payload);
      }
      syncStatus.value = "上次同步 " + new Date().toLocaleTimeString();
    } catch (e) {
      if (!disposed) stopSync("自动同步已暂停 · " + String(e));
    } finally {
      writing = false;
      if (dirty && !disposed) schedule();
    }
  }
  scope.run(() => watch(snapshot, schedule));
  const poll = mirror ? window.setInterval(send, 60000) : 0;
  cleanup = () => {
    clearInterval(poll);
    disposed = true;
    scope.stop();
    clearTimeout(timer);
    credentials.token = credentials.secret = "";
  };
  schedule();
}
