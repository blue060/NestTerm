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
  root.querySelectorAll("input:not([type=checkbox])").forEach((x, i) => {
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

import { startSync, stopSync, automatic, passwordChange } from "../sync";
import { ref } from "vue";
test("automatic WebDAV coalesces edits and stops on conflict", async () => {
  vi.useFakeTimers();
  const state = ref("initial");
  const auth = {
    url: "https://example.invalid",
    user: "test",
    token: "fake",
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
  root.querySelectorAll("input:not([type=checkbox])").forEach((x, i) => {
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
  const consent = root.querySelector<HTMLInputElement>(".choice input[type=checkbox]")!;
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
  root.querySelectorAll("input:not([type=checkbox])").forEach((field, index) => {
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
    root.querySelectorAll("input:not([type=checkbox])").forEach((field, index) => {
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
    const input=root.querySelectorAll("input:not([type=checkbox])");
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


async function setupCloud(endpoint = "https://example.invalid/test/") {
  const root=document.createElement("div");
  const data=ref(decode(snap("one")).hosts);
  const restored=vi.fn();
  const app=createApp(Cloud,{
    addresses:()=>data.value, reconcile:(rows:typeof data.value)=>{data.value=rows},merge:vi.fn(),
    passwords:{targets:()=>[{profile:{...address("one"),id:"one",pin:"fixture",keyPath:""},stored:true}],restored}
  });
  app.mount(root);
  const set=async(selector:string,v:string)=>{
    const field=root.querySelector<HTMLInputElement>(selector)!;
    field.value=v;
    field.dispatchEvent(new Event(field.tagName==="SELECT"?"change":"input"));
    await nextTick();
  };
  await set("input[placeholder^=https]",endpoint);
  await set("input[placeholder=用户名]","demo");
  await set("input[placeholder=应用密码]","app-fixture");
  async function toggle(label:string){
    const field=[...root.querySelectorAll(".sync-scope label")].find(l=>l.textContent?.includes(label))!.querySelector("input")!;
    field.checked=!field.checked;field.dispatchEvent(new Event("change"));
    await nextTick();
  }
  const sync=()=>root.querySelector<HTMLButtonElement>(".sync-actions button")!.click();
  return {root,app,set,toggle,sync,restored,data};
}
test("部分同步仅改所选范围，密码默认关闭",async()=>{
  const {app,toggle,sync,root}=await setupCloud();
  try {
    const cloud=JSON.stringify({version:1,hosts:[],rules:[literal]});
    invoke.mockReset().mockResolvedValueOnce({data:cloud,etag:'"a"'}).mockResolvedValueOnce({etag:'"b"'});
    await toggle("关键词");
    sync();
    await vi.waitFor(()=>expect(root.textContent).toContain("同步完成"));
    expect(invoke.mock.calls.map(c=>c[0])).toEqual(["cloud_sync","cloud_sync"]);
    expect(decode(invoke.mock.calls[1][1].upload).rules).toEqual(decode(cloud).rules);
    expect(rules.value).toEqual([]);
  }finally{app.unmount()}
});
test("SSH 密码明确勾选后仅需 HTTPS 和应用密码，冲突选择按版本提交",async()=>{
  const {app,toggle,set,sync,root,restored}=await setupCloud("http://example.invalid/");
  try {
    invoke.mockReset().mockImplementation(async op=>op==="cloud_sync"?
      {data:snap("one"),etag:'"a"'}:{conflicts:{one:"version1"},versions:{},restored:[],uploaded:0});
    await toggle("SSH 密码");
    sync();await nextTick();
    expect(invoke).not.toHaveBeenCalled();
    await set("input[placeholder^=https]","https://example.invalid/");
    expect(root.querySelectorAll("input[type=password]")).toHaveLength(1);
    sync();
    await vi.waitFor(()=>expect(root.textContent).toContain("密码冲突"));
    expect(invoke.mock.calls[0][1].secret).toBe("");
    expect(restored).not.toHaveBeenCalled();
    await set(".resolution select","remote");
    invoke.mockResolvedValueOnce({data:snap("one"),etag:'"a"'}).mockResolvedValueOnce({
      conflicts:{},versions:{one:"version1"},restored:["one"],uploaded:0,
    });
    sync();
    await vi.waitFor(()=>expect(restored).toHaveBeenCalledOnce());
    expect(invoke.mock.calls.at(-1)?.[1].targets[0].choice).toEqual({side:"remote",version:"version1"});
    expect(invoke.mock.calls.at(-1)?.[1]).toMatchObject({user:"demo",token:"app-fixture"});
    expect(invoke.mock.calls.at(-1)?.[1]).not.toHaveProperty("secret");
    expect(JSON.stringify(localStorage)).not.toContain("app-fixture");
  }finally{app.unmount()}
});
test("数据变动策略在设置关闭后持续生效，空闲不轮询，密码更新和连续更改合并提交", async()=>{
  const {app,toggle,set,sync,data}=await setupCloud();
  let cloud=snap("one");
  invoke.mockReset().mockImplementation(async (op,args)=>{
    if(op==="sync_passwords")return {conflicts:{},versions:{},restored:[],uploaded:0};
    if(args.upload)cloud=args.upload;
    return {data:cloud,etag:'"1"'};
  });
  await set("[aria-label=同步策略]","change");
  await toggle("SSH 密码");
  sync();
  await vi.waitFor(()=>expect(automatic.value).toBe(true));
  app.unmount();
  vi.useFakeTimers();
  try{
    invoke.mockClear();
    await vi.advanceTimersByTimeAsync(65000);
    expect(invoke).not.toHaveBeenCalled();
    data.value[0].name="draft";
    await vi.advanceTimersByTimeAsync(1000);
    data.value[0].name="changed";
    await vi.advanceTimersByTimeAsync(2600);
    expect(decode(cloud).hosts[0].name).toBe("changed");
    expect(invoke.mock.calls.map(c=>c[0])).toEqual(["cloud_sync","cloud_sync","sync_passwords"]);
    invoke.mockClear();
    passwordChange.value++;
    await vi.advanceTimersByTimeAsync(2600);
    expect(invoke.mock.calls.map(c=>c[0])).toEqual(["cloud_sync","sync_passwords"]);
    stopSync();
    data.value[0].name="manual";
    await vi.advanceTimersByTimeAsync(3000);
    expect(invoke).toHaveBeenCalledTimes(2);
  }finally{stopSync()}
});

test("退出同步页后，迟到的上传结果不读取凭据也不启用变动同步",async()=>{
  const {app,toggle,set,sync}=await setupCloud();
  let finish!:()=>void;
  invoke.mockReset().mockRejectedValueOnce("WebDAV 404：missing")
    .mockImplementationOnce(()=>new Promise(resolve=>{finish=()=>resolve({etag:'"uploaded"'})}));
  await set("[aria-label=同步策略]","change");
  await toggle("SSH 密码");
  sync();
  await vi.waitFor(()=>expect(finish).toBeTypeOf("function"));
  app.unmount();
  finish();
  await new Promise(resolve=>setTimeout(resolve,0));
  expect(invoke).toHaveBeenCalledTimes(2);
  expect(automatic.value).toBe(false);
});
test("自动拉取合并不会回触发第二轮同步", async()=>{
  vi.useFakeTimers();
  const state=ref(snap("a"));
  invoke.mockReset().mockImplementation(async(_,args)=>({etag:'"new"',data:args.upload||snap("a","b")}));
  try{
    startSync({url:"https://example.invalid/",user:"fixture",token:"fixture",etag:'"old"'},
      ()=>state.value,{base:state.value,remove:false,onChange:true,apply:next=>{state.value=JSON.stringify(next)}});
    state.value=snap("a","c");
    await vi.advanceTimersByTimeAsync(12000);
    expect(decode(state.value).hosts).toHaveLength(3);
    expect(invoke).toHaveBeenCalledTimes(2);
  }finally{stopSync()}
});

import { library } from "../macros";
import { categories, saved, keyMap, defaultMap } from "../preferences";
import { keyChange } from "../sync";
test("WebDAV 六项范围可独立勾选，宏、键盘与分组代码片段双向合并，不触碰主机和高亮",async()=>{
  const {app,root,sync,toggle,data}=await setupCloud();
  const old=[...saved.value];
  const macro={name:"test",steps:[{data:"pwd\r",wait:0}]};
  const keyboard={...defaultMap,t:"k",k:"t"};
  let cloud=JSON.stringify({...decode(snap("other")),rules:[literal],macros:[macro],keyboard,snippets:[{command:"whoami",group:"session"}]});
  invoke.mockReset().mockImplementation(async(op,args)=>{
    expect(op).toBe("cloud_sync");
    if(args.upload)cloud=args.upload;
    return {etag:'"abc"',data:cloud};
  });
  try {
    expect([...root.querySelectorAll(".sync-scope label:not(.sync-password)")].map(l=>l.textContent?.trim())).toEqual(["我的主机","我的密钥","关键词高亮","宏","键盘","代码片段"]);
    await toggle("我的主机"); await toggle("关键词");
    expect(root.querySelector(".sync-password")).toBeNull();
    await toggle("宏"); await toggle("键盘"); await toggle("代码片段");
    saved.value=["uptime"];
    sync();
    await vi.waitFor(()=>expect(root.textContent).toContain("同步完成"));
    expect(library.value).toEqual([macro]);
    expect(keyMap.value).toEqual(keyboard);
    expect(categories.value).toEqual([["whoami","session"]]);
    expect(saved.value).toEqual(["whoami","uptime"]);
    expect(rules.value).toEqual([]);
    expect(data.value[0].name).toBe("one");
    expect(decode(cloud).hosts).toEqual(decode(snap("other")).hosts);
    expect(decode(cloud).rules).toEqual(validateRules([literal]));
    await toggle("键盘");await toggle("代码片段");
    keyMap.value={...defaultMap}; saved.value=[];
    library.value[0].steps[0].data="hostname\r";
    invoke.mockClear();
    sync();
    await vi.waitFor(()=>expect(invoke).toHaveBeenCalledTimes(2));
    expect(decode(cloud).macros?.[0].steps[0].data).toBe("hostname\r");
    expect(decode(cloud).keyboard).toEqual(keyboard);
    expect(decode(cloud).snippets).toHaveLength(2);
    expect(saved.value).toEqual([]);
  }finally{app.unmount();library.value=[];saved.value=old;categories.value=[];keyMap.value={...defaultMap}}
});
test("仅同步我的密钥时，不读取或写入其他范围，生成密钥触发一次变动同步",async()=>{
  const {app,toggle,sync,set,data}=await setupCloud();
  try{
    await toggle("我的主机");await toggle("关键词");await toggle("我的密钥");
    await set("[aria-label=同步策略]","change");
    invoke.mockReset().mockResolvedValue([1,0]);
    sync();
    await vi.waitFor(()=>expect(automatic.value).toBe(true));
    expect(invoke.mock.calls.map(c=>c[0])).toEqual(["sync_keys"]);
    expect(invoke.mock.calls[0][1]).toEqual({url:"https://example.invalid/test/",user:"demo",token:"app-fixture"});
    vi.useFakeTimers();
    data.value[0].name="skip";
    await vi.advanceTimersByTimeAsync(3000);
    expect(invoke).toHaveBeenCalledTimes(1);
    keyChange.value++;
    await vi.advanceTimersByTimeAsync(3000);
    expect(invoke.mock.calls.map(c=>c[0])).toEqual(["sync_keys","sync_keys"]);
  }finally{stopSync();app.unmount()}
});
test("拒绝异常快捷键、多行代码片段和无效宏，双端同时修改宏会提示冲突",()=>{
  const rows=decode(snap());
  for (const bad of [{keyboard:{...defaultMap,k:"b"}},{snippets:[{command:"bad\ncommand",group:""}]},{macros:[{name:"test",steps:[{data:"x",wait:-1}]}]}])
    expect(()=>decode(JSON.stringify({...rows,...bad}))).toThrow();
  const version=(data:string)=>({...rows,macros:[{name:"one",steps:[{data,wait:1}]}]});
  expect(()=>combine(version("first"),version("a"),version("b"),true)).toThrow("冲突");
  expect(combine(version("first"),version("a"),version("b"),true,()=>"remote")).toEqual(version("b"));
});
