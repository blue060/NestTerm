// @vitest-environment jsdom
import { test, expect, vi, afterEach } from "vitest";
import { createApp, nextTick } from "vue";
import {
  capture,
  recording,
  draftSteps,
  startRecording,
  replay,
  interrupt,
  playing,
} from "../macros";
import { live } from "../sessions";
import { validateRules, rules } from "../rules";
import { matches } from "../match";
import { columns } from "../highlight";
import Cloud from "../Cloud.vue";
const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
const target = () => ({
  name: "fixture",
  write: vi.fn(async (_s: string) => {}),
  focus: vi.fn(),
});
afterEach(() => {
  live.clear();
  interrupt("a");
  draftSteps.value = [];
  localStorage.clear();
  rules.value = [];
  vi.useRealTimers();
});
test("capture stays in one session, keeps control bytes, never auto-saves and cancels pending playback", async () => {
  vi.useFakeTimers();
  const a = target();
  live.set("a", a);
  startRecording("a");
  capture("other", "ignored");
  capture("a", "\x1b[Z");
  expect(recording.value).toBe("a");
  interrupt("a");
  expect(draftSteps.value).toEqual([{ wait: 0, data: "\x1b[Z" }]);
  expect(localStorage.macros).toBeUndefined();
  const task = replay(
    "a",
    [...draftSteps.value, { wait: 50, data: "pwd\r" }],
    1,
  );
  await vi.advanceTimersByTimeAsync(10);
  interrupt("a");
  await vi.advanceTimersByTimeAsync(51);
  await task;
  expect(playing.value).toBe("");
  expect(a.write.mock.calls).toEqual([["\x1b[Z"]]);
});
test("reconnect cannot receive an old playback", async () => {
  vi.useFakeTimers();
  const a = target(),
    b = target();
  live.set("a", a);
  const task = replay("a", [{ wait: 100, data: "x" }], 2);
  live.set("a", b);
  await vi.advanceTimersByTimeAsync(60);
  await task;
  expect(a.write).not.toHaveBeenCalled();
  expect(b.write).not.toHaveBeenCalled();
});
const literal = {
  text: "a.b",
  regex: false,
  caseSensitive: false,
  enabled: true,
  fg: "#ffffff",
  bg: "#002233",
};
test("literal metacharacters, overlapping rules, regex, case and bounds", () => {
  const list = validateRules([
    literal,
    { ...literal, text: "b|ERR[0-9]+", regex: true, caseSensitive: true },
  ]);
  expect(matches(["A.B ERR32 err1"], list)).toEqual([
    [0, 0, 3, 0],
    [0, 4, 9, 1],
  ]);
  expect(() =>
    validateRules([{ ...literal, text: "[", regex: true }]),
  ).toThrow();
  expect(() => validateRules(new Array(33).fill(literal))).toThrow();
  expect(matches(["x".repeat(512)], [{ ...literal, text: "x" }])).toHaveLength(
    300,
  );
});
test("wide and combining cells map to visual columns", () => {
  const cells = ["中", "", "é", "x"];
  expect(
    columns(
      {
        length: 4,
        getCell: (i: number) => ({
          getChars: () => cells[i],
          getWidth: () => [2, 0, 1, 1][i],
        }),
      } as any,
      1,
      3,
    ),
  ).toEqual([2, 1]);
});
test("WebDAV preview requires confirmation and keeps tokens and unlock secrets out of persistence", async () => {
  const root = document.createElement("div"),
    merge = vi.fn();
  const app = createApp(Cloud, { addresses: () => [], merge });
  app.mount(root);
  invoke
    .mockResolvedValueOnce({
      etag: '"v1"',
      data: JSON.stringify({ version: 1, hosts: [], rules: [literal] }),
    })
    .mockResolvedValueOnce({ etag: '"v2"' });
  const vals = [
    "https://example.test/vault",
    "alice",
    "example-token",
    "only-fixture-pass",
  ];
  root.querySelectorAll("input").forEach((x, i) => {
    x.value = vals[i];
    x.dispatchEvent(new Event("input"));
  });
  await nextTick();
  const press = async (label: string) => {
    Array.from(root.querySelectorAll("button"))
      .find((b) => b.textContent?.includes(label))!
      .click();
    await nextTick();
    await nextTick();
  };
  await press("下载预览");
  await vi.waitFor(() => expect(root.textContent).toContain("合并到本机"));
  expect(merge).not.toHaveBeenCalled();
  await press("合并到本机");
  expect(merge).toHaveBeenCalledOnce();
  await press("上传快照");
  expect(invoke).toHaveBeenCalledTimes(1);
  await press("确认写入");
  expect(invoke.mock.calls[1][1].etag).toBe('"v1"');
  expect(JSON.parse(invoke.mock.calls[1][1].upload)).toEqual({
    version: 1,
    hosts: [],
    rules: [literal],
  });
  for (const v of vals.slice(2))
    expect(JSON.stringify(localStorage)).not.toContain(v);
  app.unmount();
});

import { startSync, stopSync, automatic } from "../sync";
import { ref } from "vue";
test("automatic WebDAV coalesces edits and stops on conflict", async () => {
  vi.useFakeTimers();
  const state = ref("initial");
  const auth = {
    url: "https://example.invalid",
    user: "test",
    token: "fake",
    secret: "fixture",
    etag: '"1"',
  };
  try {
    invoke
      .mockReset()
      .mockResolvedValueOnce({ etag: '"2"' })
      .mockRejectedValueOnce("412");
    startSync(auth, () => state.value);
    state.value = "merged";
    await nextTick();
    await vi.advanceTimersByTimeAsync(2501);
    expect(invoke).toHaveBeenCalledWith(
      "cloud_sync",
      expect.objectContaining({ etag: '"1"', upload: "merged" }),
    );
    state.value = "next";
    await nextTick();
    await vi.advanceTimersByTimeAsync(2501);
    expect(invoke.mock.calls[1][1].etag).toBe('"2"');
    expect(automatic.value).toBe(false);
    expect(auth.token).toBe("");
    state.value = "stopped";
    await vi.advanceTimersByTimeAsync(5000);
    expect(invoke).toHaveBeenCalledTimes(2);
  } finally {
    stopSync();
    vi.useRealTimers();
  }
});

import { combine, decode } from "../mirror";
const address = (name: string) => ({
  name,
  host: name + ".invalid",
  user: "demo",
  port: 22,
  group: "",
});
const snap = (...names: string[]) =>
  JSON.stringify({ version: 1, hosts: names.map(address), rules: [] });
test("WebDAV reconciles disjoint changes, blocks conflicts, missing or duplicated identities", () => {
  const base = decode(snap("one", "two"));
  expect(
    combine(
      base,
      decode(snap("two", "local")),
      decode(snap("one", "cloud")),
      true,
    )
      .hosts.map((x) => x.name)
      .sort(),
  ).toEqual(["cloud", "local"]);
  expect(() => combine(base, decode(snap("one")), base, false)).toThrow(/删除/);
  const changed = decode(snap("one", "two"));
  changed.hosts[0].group = "new";
  expect(() => combine(base, changed, decode(snap("two")), true)).toThrow(
    /冲突/,
  );
  expect(() => combine(base, base, decode(snap("one", "one")), true)).toThrow(
    /重复/,
  );
  expect(() => decode('{"version":1,"hosts":[{}]}')).toThrow();
});
test("automatic pull applies remote deletion, then uploads local deletion using fresh ETag; stop cancels polling", async () => {
  vi.useFakeTimers();
  const state = ref(snap("first", "second"));
  let cloud = state.value,
    version = 1;
  invoke.mockReset().mockImplementation(async (_cmd, args) => {
    if (args.upload !== null) {
      expect(args.etag).toBe('"' + version + '"');
      cloud = args.upload;
      version++;
    }
    return { etag: '"' + version + '"', data: cloud };
  });
  try {
    startSync(
      {
        url: "https://test.invalid",
        token: "fake",
        secret: "secret",
        user: "demo",
        etag: '"1"',
      },
      () => state.value,
      {
        base: state.value,
        remove: true,
        apply(v) {
          state.value = JSON.stringify(v);
        },
      },
    );
    await vi.advanceTimersByTimeAsync(2600);
    cloud = snap("second");
    version++;
    await vi.advanceTimersByTimeAsync(58000);
    expect(decode(state.value)).toEqual(decode(cloud));
    state.value = snap();
    await vi.advanceTimersByTimeAsync(3000);
    expect(cloud).toBe(snap());
    stopSync();
    const count = invoke.mock.calls.length;
    await vi.advanceTimersByTimeAsync(120000);
    expect(invoke.mock.calls).toHaveLength(count);
  } finally {
    stopSync();
    vi.useRealTimers();
  }
});

test("WebDAV restart reconciles another device's deletion and resolves concurrent edits per host", async () => {
  const endpoint = "http://example.invalid/device";
  const base = decode(snap("a", "b", "c", "d"));
  const local = decode(snap("a", "b", "c", "d", "added"));
  const remote = decode(snap("a", "c"));
  local.hosts[0].group = "local";
  remote.hosts[0].group = "cloud";
  local.hosts[2].group = "mine";
  remote.hosts[1].group = "theirs";
  local.hosts[3].group = "changed";
  localStorage.setItem(
    "mirror:" + JSON.stringify(["webdav", endpoint, "alice"]),
    JSON.stringify(base),
  );
  const root = document.createElement("div"),
    reconcile = vi.fn();
  const app = createApp(Cloud, {
    addresses: () => local.hosts,
    merge: vi.fn(),
    reconcile,
  });
  app.mount(root);
  invoke.mockResolvedValueOnce({ etag: '"v2"', data: JSON.stringify(remote) });
  root.querySelectorAll("input").forEach((x, i) => {
    x.value = [endpoint, "alice", "test-private", "123456"][i];
    x.dispatchEvent(new Event("input"));
  });
  await nextTick();
  expect(root.textContent).toContain("明文");
  const find = (label: string) =>
    Array.from(root.querySelectorAll("button")).find((b) =>
      b.textContent?.includes(label),
    )!;
  find("下载预览").click();
  await vi.waitFor(() =>
    expect(root.querySelectorAll("label select").length).toBe(3),
  );
  expect(find("合并到本机").disabled).toBe(true);
  root.querySelectorAll<HTMLSelectElement>("label select").forEach((x, i) => {
    x.value = i === 1 ? "remote" : "local";
    x.dispatchEvent(new Event("change"));
  });
  await nextTick();
  expect(find("合并到本机").disabled).toBe(true);
  const consent = root.querySelector<HTMLInputElement>("input[type=checkbox]")!;
  consent.checked = true;
  consent.dispatchEvent(new Event("change"));
  await nextTick();
  find("合并到本机").click();
  expect(reconcile.mock.calls[0][0].map((r: any) => [r.name, r.group])).toEqual(
    [
      ["a", "local"],
      ["c", "theirs"],
      ["d", "changed"],
      ["added", ""],
    ],
  );
  app.unmount();
});

test.each(["closed", "missing", "changed"])("ignore stale WebDAV download after %s", async scenario => {
  const root = document.createElement("div");
  const local = decode(snap("local")).hosts;
  const reconcile = vi.fn();
  const app = createApp(Cloud, { addresses: () => local, merge: vi.fn(), reconcile });
  let finish!: () => void;
  invoke.mockReset().mockImplementation(() => new Promise((resolve, reject) => {
    finish = () => scenario === "missing"
      ? reject("WebDAV 404：未找到快照")
      : resolve({ data: snap("remote"), etag: '"old"' });
  }));
  app.mount(root);
  root.querySelectorAll("input").forEach((field, index) => {
    field.value = ["https://dav.example.test/", "demo", "fixture"][index];
    field.dispatchEvent(new Event("input"));
  });
  await nextTick();
  root.querySelector<HTMLButtonElement>(".sync-actions button")!.click();
  if (scenario === "changed") local[0].name = "edited";
  else app.unmount();
  finish();
  await new Promise(resolve => setTimeout(resolve, 0));
  if (scenario === "changed") {
    expect(root.textContent).toContain("本机内容已变更");
    app.unmount();
  }
  expect(invoke).toHaveBeenCalledTimes(1);
  expect(reconcile).not.toHaveBeenCalled();
});

test.each(["create", "merge", "denied"])("one-click WebDAV %s", async scenario => {
  const root = document.createElement("div");
  const local = decode(snap("local")).hosts;
  const app = createApp(Cloud, {
    addresses: () => local,
    merge: vi.fn(),
    reconcile: (rows: typeof local) => local.splice(0, local.length, ...rows),
  });
  app.mount(root);
  try {
    invoke.mockReset().mockImplementation(async (_, args) => {
      if (args.upload) return { etag: '"new"' };
      if (scenario === "denied") throw "WebDAV 403";
      if (scenario === "create") throw "WebDAV 404：未找到快照";
      return { data: snap("remote"), etag: '"old"' };
    });
    root.querySelectorAll("input").forEach((field, index) => {
      field.value = ["https://dav.example.test/", "demo", "only-test"][index];
      field.dispatchEvent(new Event("input"));
    });
    await nextTick();
    root.querySelector<HTMLButtonElement>(".sync-actions button")!.click();
    await vi.waitFor(() => expect(root.textContent).toContain(scenario === "denied" ? "403" : "同步完成"));
    expect(invoke).toHaveBeenCalledTimes(scenario === "denied" ? 1 : 2);
    if (scenario !== "denied") {
      const args = invoke.mock.calls[1][1];
      expect(args.etag).toBe(scenario === "create" ? "" : '"old"');
      expect(decode(args.upload).hosts).toHaveLength(scenario === "create" ? 1 : 2);
    }
  } finally {
    app.unmount();
  }
});

test("WebDAV 默认只需应用密码，未填写独立口令也能下载",async()=>{
  const root=document.createElement("div");
  const app=createApp(Cloud,{addresses:()=>[],merge:vi.fn()});
  app.mount(root);
  try{
    invoke.mockResolvedValueOnce({etag:'"fixture"',data:JSON.stringify({version:1,hosts:[],rules:[]})});
    const input=root.querySelectorAll("input");
    expect(input).toHaveLength(3);
    expect(root.textContent).not.toContain("兼容旧版加密快照");
    ["https://example.test/backup","demo","demo-app-password"].forEach((v,i)=>{
      input[i].value=v;
      input[i].dispatchEvent(new Event("input"));
    });
    await nextTick();
    Array.from(root.querySelectorAll("button")).find(b=>b.textContent?.includes("下载预览"))!.click();
    await vi.waitFor(()=>expect(root.textContent).toContain("合并到本机"));
    expect(invoke.mock.calls.at(-1)?.[1]).toMatchObject({service:"webdav",secret:"",token:"demo-app-password"});
    expect(JSON.stringify(localStorage)).not.toContain("demo-app-password");
  }finally{app.unmount()}
})
