// @vitest-environment jsdom
import { test, vi, expect } from "vitest";
import { createApp, nextTick } from "vue";
import App from "../App.vue";
const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke:(op:string,...args:unknown[])=>op==="storage_restore"?Promise.resolve([]):invoke(op,...args) }));
vi.mock("../Files.vue", () => ({ default: { template: "<div>files</div>" } }));
vi.mock("../Shell.vue", () => ({ default: { template: "<div>shell</div>" } }));
test.each([false,true])("JSON import uses stored authentication after fingerprint confirmation (key=%s)", async (key) => {
  localStorage.clear();
  const entry = {host:"localhost",user:"demo",name:"demo",group:"",port:22};
  invoke.mockReset().mockImplementation(async (cmd, args) => {
    if (cmd === "import_termora") return [[entry], 0, 1];
    if (cmd === "import_passwords") return [[args.targets[0].id], 0, key ? [[args.targets[0].id,"/test/tn-key.key"]] : []];
    if (cmd === "probe") return "fixture-pin";
  });
  const root = document.createElement("div");
  document.body.append(root);
  const app = createApp(App);
  app.mount(root);
  const click = async (selector: string, label = "") => {
    Array.from(root.querySelectorAll<HTMLButtonElement>(selector))
      .find(button => button.textContent?.includes(label))!.click();
    await nextTick();
  };
  try {
    await click(".prefs");
    await click(".categories button", "同步");
    const input = root.querySelector<HTMLInputElement>("input[type=file]")!;
    const text = JSON.stringify([{...entry,password:"fixture-only"}]);
    Object.defineProperty(input, "files", { value: [{name:"hosts.json",size:text.length,text:async()=>text}] });
    input.dispatchEvent(new Event("change"));
    await nextTick();
    const unlock = root.querySelector<HTMLInputElement>("input[placeholder^=Termora]")!;
    unlock.value = " fixture ";
    unlock.dispatchEvent(new Event("input"));
    await click("button", "导入并保存凭据");
    expect(invoke).toHaveBeenCalledWith("import_termora", expect.objectContaining({password:" fixture "}));
    await vi.waitFor(() => expect(JSON.parse(localStorage.hosts)[0].stored).toBe(true));
    expect(localStorage.hosts).not.toContain("fixture-only");
    expect(JSON.parse(localStorage.hosts)[0].keyPath).toBe(key ? "/test/tn-key.key" : "");
    root.querySelector(".preferences")!.dispatchEvent(new Event("submit",{cancelable:true}));
    await nextTick();
    await click(".tree-body .row button");
    await vi.waitFor(() => expect(root.textContent).toContain("fixture-pin"));
    expect(invoke.mock.calls.some(([cmd]) => cmd === "authenticate")).toBe(false);
    await click("button","已核对");
    await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith("authenticate",expect.objectContaining({source:"stored",password:""})));
  } finally {
    app.unmount();
    root.remove();
  }
});

test("editing the proxy preserves imported credentials, clearing them detaches the locked key", async () => {
  localStorage.clear();
  localStorage.hosts = JSON.stringify([{id:"k",host:"localhost",name:"demo",user:"fixture",
    port:22,stored:true,importedKey:true,keyPath:"/fixture.key"}]);
  invoke.mockReset().mockResolvedValue(undefined);
  const root = document.createElement("div");
  document.body.append(root);
  const app = createApp(App);
  app.mount(root);
  const click = async (selector: string, label = "") => {
    Array.from(root.querySelectorAll<HTMLButtonElement>(selector))
      .find(button => button.textContent?.trim() === label)!.click();
    await nextTick();
  };
  try {
    await click('[title="编辑主机"]');
    await click(".host-edit button","代理");
    const proxy = root.querySelector<HTMLInputElement>('[placeholder="留空直连"]')!;
    proxy.value = "localhost";
    proxy.dispatchEvent(new Event("input"));
    await nextTick();
    root.querySelector<HTMLButtonElement>(".host-edit .primary")!.click();
    await vi.waitFor(() => expect(JSON.parse(localStorage.hosts)[0]).toMatchObject({proxyHost:"localhost",stored:true}));
    expect(invoke.mock.calls.some(([cmd])=>cmd==="forget")).toBe(false);
    await click('[title="编辑主机"]');
    await click(".host-options button","清除凭据");
    await vi.waitFor(() => expect(JSON.parse(localStorage.hosts)[0]).toMatchObject({stored:false,keyPath:"",importedKey:false}));
    expect(invoke).toHaveBeenCalledWith("forget",expect.objectContaining({profile:expect.objectContaining({keyPath:"/fixture.key"})}));
  } finally { app.unmount(); root.remove(); }
});

test("a slow fingerprint probe cannot replace a newer pinned login", async () => {
  localStorage.clear();
  localStorage.hosts = JSON.stringify(["slow","fast"].map(id=>({id,name:id,host:id,user:"fixture",port:22,stored:true})));
  localStorage.setItem('["fast",22]',"pin");
  let resolveProbe!: (s:string)=>void, resolveLogin!: ()=>void;
  invoke.mockReset().mockImplementation((cmd) => {
    if(cmd==="probe") return new Promise<string>(r=>resolveProbe=r);
    if(cmd==="authenticate") return new Promise<void>(r=>resolveLogin=r);
    return Promise.resolve();
  });
  const root = document.createElement("div");
  document.body.append(root);
  const app = createApp(App);
  app.mount(root);
  try {
    const open = (name:string) => Array.from(root.querySelectorAll<HTMLButtonElement>(".home-host"))
      .find(b=>b.textContent?.includes(name))!.click();
    open("slow");
    await nextTick();
    open("fast");
    await nextTick();
    resolveProbe("old-fingerprint");
    await nextTick();
    await nextTick();
    expect(root.textContent).not.toContain("old-fingerprint");
    expect(root.querySelector(".connection-progress")?.textContent).toContain("fast");
    resolveLogin();
    await vi.waitFor(()=>expect(root.textContent).toContain("shell"));
  } finally { app.unmount(); root.remove(); }
});

test("terminal page saves and opens a local program without probing SSH", async () => {
  localStorage.clear();
  invoke.mockReset().mockResolvedValue(undefined);
  const root = document.createElement("div");
  document.body.append(root);
  const app = createApp(App);
  app.mount(root);
  try {
    root.querySelector<HTMLButtonElement>(".add-icon")!.click();
    await nextTick();
    Array.from(root.querySelectorAll<HTMLButtonElement>(".host-layout .categories button"))
      .find(button => button.textContent === "终端")!.click();
    await nextTick();
    const protocol = root.querySelector<HTMLSelectElement>(".host-page select")!;
    protocol.value = "本地终端";
    protocol.dispatchEvent(new Event("change"));
    await nextTick();
    const program = root.querySelector<HTMLInputElement>(".host-page input")!;
    program.value = "pwsh.exe -NoProfile";
    program.dispatchEvent(new Event("input"));
    root.querySelector<HTMLButtonElement>(".host-end .primary")!.click();
    await nextTick();
    expect(root.textContent).toContain("不支持命令参数");
    expect(localStorage.hosts).toBeUndefined();
    program.value = "pwsh.exe";
    program.dispatchEvent(new Event("input"));
    expect(root.textContent).not.toContain("测试连接");
    root.querySelector<HTMLButtonElement>(".host-end .primary")!.click();
    await nextTick();
    expect(JSON.parse(localStorage.hosts)[0]).toMatchObject({ local: true, localProgram: "pwsh.exe", stored: false });
    expect(root.querySelector(".home-host")?.getAttribute("title")).toBe("pwsh.exe");
    root.querySelector<HTMLButtonElement>(".tree-body .row button")!.click();
    await nextTick();
    expect(root.querySelector(".session-tab")?.textContent).toContain("pwsh.exe");
    expect(invoke.mock.calls.some(([cmd]) => ["authenticate","probe","save_credential"].includes(cmd))).toBe(false);
  } finally {
    app.unmount();
    root.remove();
  }
});

test("serial settings hide SSH controls and save without SSH credentials",async()=>{
  localStorage.clear();
  invoke.mockReset().mockImplementation(async op => op==="serial_ports"?["COM7"]:undefined);
  const root=document.createElement("div");
  document.body.append(root);
  const app=createApp(App);
  app.mount(root);
  try {
    root.querySelector<HTMLButtonElement>(".add-icon")!.click();
    await nextTick();
    const protocol=root.querySelector<HTMLSelectElement>(".host-page select")!;
    protocol.value="串口";
    protocol.dispatchEvent(new Event("change"));
    await vi.waitFor(()=>expect(root.textContent).toContain("COM7"));
    const device=root.querySelector<HTMLSelectElement>(".host-page select")!;
    device.value="COM7";
    device.dispatchEvent(new Event("change"));
    await nextTick();
    const categories=root.querySelector(".host-layout .categories")!;
    expect(categories.textContent).not.toContain("跳板机");
    Array.from(categories.querySelectorAll("button")).find(b=>b.textContent==="终端")!.click();
    await nextTick();
    expect(root.querySelector(".host-page")!.textContent).not.toContain("登录自动应答");
    root.querySelector<HTMLButtonElement>(".host-end .primary")!.click();
    await nextTick();
    expect(JSON.parse(localStorage.hosts)[0]).toMatchObject({protocol:"串口",device:"COM7",stored:false});
    expect(root.querySelector(".tree-body .row button")?.getAttribute("title")).toBe("COM7");
    expect(invoke.mock.calls.some(([cmd])=>["authenticate","probe","save_credential"].includes(cmd))).toBe(false);
  }finally{app.unmount();root.remove()}
});

test("legacy host, opt-in storage, SFTP reuses stored choice and editing identity forgets old entry", async () => {
  localStorage.hosts = JSON.stringify([
    {
      id: "fixture",
      name: "sample",
      group: "local",
      host: "localhost",
      user: "alice",
      port: 22,
    },
  ]);
  localStorage.setItem('["localhost",22]', "pin");
  invoke.mockImplementation(async (op) => (op === "probe" ? "pin" : undefined));
  const root = document.createElement("div");
  document.body.append(root);
  const app = createApp(App);
  app.mount(root);
  const click = async (selector: string) => {
    root.querySelector<HTMLElement>(selector)!.click();
    await nextTick();
  };
  const type = async (selector: string, text: string) => {
    const field = root.querySelector<HTMLInputElement>(selector)!;
    field.value = text;
    field.dispatchEvent(new Event("input"));
    await nextTick();
  };
  await click(".row button");
  await type("input[type=password]", "only-test-secret");
  await click("form input[type=checkbox]");
  await click("form .primary");
  await vi.waitFor(() => expect(root.textContent).toContain("shell"));
  expect(localStorage.hosts).not.toContain("only-test-secret");
  expect(JSON.parse(localStorage.hosts)[0].stored).toBe(true);
  await click('[title="SFTP 文件管理"]');
  expect(root.querySelector("input[type=password]")).toBeNull();
  await vi.waitFor(() => expect(root.textContent).toContain("files"));
  const auth = invoke.mock.calls.filter(([op]) => op === "authenticate");
  expect(auth.map(([, args]) => args.source)).toEqual(["save", "stored"]);
  expect(auth[1][1].password).toBe("");
  await click(".row button");
  await vi.waitFor(() =>
    expect(root.querySelectorAll(".workspace>.stage>div")).toHaveLength(3),
  );
  await click('button[title^="左右分屏"]');
  const visible = () =>
    Array.from(
      root.querySelectorAll<HTMLElement>(".workspace>.stage>div"),
    ).filter(
      (el) => el.style.display !== "none" && !el.classList.contains("parked"),
    );
  expect(visible()).toHaveLength(2);
  await click('button[title^="上下分屏"]');
  expect(root.querySelector(".workspace.vertical")).not.toBeNull();
  await click('button[title^="上下分屏"]');
  expect(visible()).toHaveLength(1);
  await click('[title="编辑主机"]');
  await type('input[placeholder="主机名或 IP"]', "other");
  await click("form .primary");
  await vi.waitFor(() =>
    expect(JSON.parse(localStorage.hosts)[0].stored).toBe(false),
  );
  expect(invoke.mock.calls.at(-1)?.[1].profile.host).toBe("localhost");
  app.unmount();
  root.remove();
});
test("同一 IPv6 地址有多份配置时先选择，避免绕过保存的连接配置", async () => {
  localStorage.clear();
  localStorage.hosts = JSON.stringify(["a","b"].map(id => ({
    id, name:id, host:"::1", user:"qa", port:2222, stored:true,
  })));
  invoke.mockReset().mockResolvedValue(undefined);
  const root = document.createElement("div");
  const app = createApp(App);
  app.mount(root);
  try {
    const field = root.querySelector<HTMLInputElement>(".home-search input")!;
    field.value = "ssh://qa@[::1]:2222";
    field.dispatchEvent(new Event("input"));
    field.dispatchEvent(new KeyboardEvent("keydown", {key:"Enter"}));
    await nextTick();
    expect(root.textContent).toContain("多个连接配置");
    expect(root.querySelectorAll(".home-host")).toHaveLength(2);
    expect(invoke.mock.calls.some(([op]) => ["authenticate","probe"].includes(op))).toBe(false);
  } finally { app.unmount(); }
});

test("quick SSH parses IPv6 and does not save temporary credentials", async () => {
  localStorage.clear();
  invoke
    .mockReset()
    .mockImplementation(async (op) =>
      op === "probe" ? "sha-test" : undefined,
    );
  const root = document.createElement("div");
  document.body.append(root);
  const app = createApp(App);
  app.mount(root);
  expect(root.querySelector(" .home-search input")).toBeTruthy()
  expect(root.querySelector(".home-logo")?.getAttribute("aria-label")).toBe("NestTerm")
  root.querySelector<HTMLButtonElement>('button[title="快速连接"]')!.click()
  await nextTick()
  const field = root.querySelector<HTMLInputElement>(".home-search input")!;
  field.value = "qa@[::1]:2222";
  field.dispatchEvent(new Event("input"));
  field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter" }));
  await vi.waitFor(() => expect(root.textContent).toContain("已核对"));
  expect(invoke.mock.calls[0][1]).toEqual({ host: "::1", port: 2222 });
  root.querySelector<HTMLButtonElement>("form .primary")!.click();
  await nextTick();
  const pw = root.querySelector<HTMLInputElement>("input[type=password]")!;
  pw.value = "fixture-secret";
  pw.dispatchEvent(new Event("input"));
  await nextTick();
  root.querySelector<HTMLButtonElement>("form .primary")!.click();
  await vi.waitFor(() => expect(root.textContent).toContain("shell"));
  expect(localStorage.workspace).not.toContain("fixture-secret");
  expect(localStorage.hosts).toBeUndefined();
  app.unmount();
  root.remove();
});

test("favorites persist, cloning keeps credentials separate, splitting one session authenticates again", async () => {
  localStorage.clear();
  localStorage.hosts = JSON.stringify([
    {
      id: "a",
      name: "A",
      host: "localhost",
      user: "fixture",
      port: 22,
      stored: true,
    },
  ]);
  localStorage.setItem('["localhost",22]', "pin");
  invoke
    .mockReset()
    .mockImplementation(async (op) => (op === "probe" ? "pin" : undefined));
  const root = document.createElement("div");
  document.body.append(root);
  const app = createApp(App);
  app.mount(root);
  async function click(selector: string) {
    root.querySelector<HTMLElement>(selector)!.click();
    await nextTick();
  }
  try {
    await click('[title="仅显示收藏"]');
    expect(root.querySelector(".row")).toBeNull();
    await click('[title="仅显示收藏"]');
    await click('[title="编辑主机"]');
    await click(".host-options button");
    await click("form .primary");
    expect(JSON.parse(localStorage.hosts)[0].favorite).toBe(true);
    await click('[title="编辑主机"]');
    await click(".host-options button:last-child");
    await click("form .primary");
    const copy = JSON.parse(localStorage.hosts)[1];
    expect(copy.id).not.toBe("a");
    expect(copy.stored).toBe(false);
    await click(".row button");
    await vi.waitFor(() => expect(root.textContent).toContain("shell"));
    await click('[title^="左右分屏"]');
    await vi.waitFor(() => expect(root.querySelector(".divider")).toBeTruthy());
    expect(
      invoke.mock.calls
        .filter(([op]) => op === "authenticate")
        .map(([, a]) => a.source),
    ).toEqual(["stored", "stored"]);
  } finally {
    app.unmount();
    root.remove();
  }
});
test("pinned login uses a single connection through the verified jump, never direct fallback", async () => {
  localStorage.clear();
  const gateway = {
    id: "gw",
    name: "Gateway",
    host: "gateway.test",
    user: "fixture",
    port: 22,
    stored: true,
  };
  const target = {
    id: "dst",
    name: "Destination",
    host: "target.test",
    user: "fixture",
    port: 22,
    jumpId: "gw",
    stored: true,
  };
  localStorage.hosts = JSON.stringify([target, gateway]);
  localStorage.setItem('["gateway.test",22]', "gateway-pin");
  localStorage.setItem('["target.test",22,"gw"]', "target-pin");
  invoke
    .mockReset()
    .mockImplementation(async (op) =>
      op === "probe" ? "target-pin" : undefined,
    );
  const root = document.createElement("div");
  document.body.append(root);
  const app = createApp(App);
  app.mount(root);
  try {
    const connect = () =>
      [...root.querySelectorAll<HTMLButtonElement>(".row button")]
        .find((b) => b.textContent?.includes("Destination"))!
        .click();
    connect();
    expect(invoke.mock.calls[0][0]).toBe("authenticate");
    const jump = invoke.mock.calls[0][1].profile.jump;
    expect(jump.profile.pin).toBe("gateway-pin");
    await vi.waitFor(() => expect(root.textContent).toContain("shell"));
    const auth = invoke.mock.calls.find(([cmd]) => cmd === "authenticate")![1];
    expect(auth.profile.jump).toEqual(jump);
    expect(auth.profile.pin).toBe("target-pin");
    localStorage.removeItem('["gateway.test",22]');
    invoke.mockClear();
    connect();
    await nextTick();
    expect(root.textContent).toContain("跳板机不可用");
    expect(invoke).not.toHaveBeenCalled();
  } finally {
    app.unmount();
    root.remove();
  }
});
test("test connection requires pin confirmation, and rejects a changed fingerprint before sending a secret", async () => {
  localStorage.clear();
  localStorage.hosts = JSON.stringify([
    { id: "test", name: "Test", user: "fixture", host: "localhost", port: 22 },
  ]);
  let pin = "fixture-pin";
  invoke
    .mockReset()
    .mockImplementation(async (cmd) => (cmd === "probe" ? pin : undefined));
  const root = document.createElement("div");
  document.body.append(root);
  const app = createApp(App);
  app.mount(root);
  const click = async (sel: string) => {
    root.querySelector<HTMLElement>(sel)!.click();
    await nextTick();
  };
  try {
    await click('[title="编辑主机"]');
    const pw = root.querySelector<HTMLInputElement>("input[type=password]")!;
    pw.value = "fixture-password";
    pw.dispatchEvent(new Event("input"));
    await nextTick();
    const button = ".host-end button:nth-last-child(2)";
    await click(button);
    await vi.waitFor(() => expect(root.textContent).toContain(pin));
    expect(invoke).toHaveBeenCalledTimes(1);
    await click(button);
    await vi.waitFor(() => expect(root.textContent).toContain("认证成功"));
    expect(invoke).toHaveBeenLastCalledWith(
      "test_connection",
      expect.objectContaining({
        source: "once",
        profile: expect.objectContaining({ pin }),
      }),
    );
    expect(pw.value).toBe("");
    expect(JSON.stringify(localStorage)).not.toContain("fixture-password");
    pin = "changed";
    await click(button);
    await vi.waitFor(() => expect(root.textContent).toContain("已拒绝连接"));
    expect(
      invoke.mock.calls.filter(([c]) => c === "test_connection"),
    ).toHaveLength(1);
  } finally {
    app.unmount();
    root.remove();
  }
});

test("stored login keeps fingerprint protection and falls back when the keychain fails", async () => {
  localStorage.clear();
  localStorage.hosts = JSON.stringify([
    {
      id: "test",
      name: "demo",
      host: "fixture.invalid",
      port: 22,
      user: "alice",
      stored: true,
    },
  ]);
  const key = '["fixture.invalid",22]';
  localStorage.setItem(key, "prior");
  invoke.mockReset().mockImplementation(async (op, args) => {
    if (op === "probe") return "verified";
    if (op === "authenticate" && args.profile.pin === "prior")
      throw Error("主机指纹已改变，已阻止认证");
    if (op === "authenticate") throw Error("fixture keychain unavailable");
  });
  const root = document.createElement("div");
  document.body.append(root);
  const app = createApp(App);
  app.mount(root);
  try {
    const click = () =>
      root.querySelector<HTMLButtonElement>(".row button")!.click();
    click();
    await vi.waitFor(() =>
      expect(root.textContent).toContain("主机指纹已改变"),
    );
    expect(root.querySelector("input[type=password]")).toBeNull();
    expect(invoke.mock.calls.map((c) => c[0])).toEqual(["authenticate"]);
    invoke.mockClear();
    root.querySelector<HTMLButtonElement>(".veil header button")!.click();
    await nextTick();
    localStorage.removeItem(key);
    click();
    await vi.waitFor(() => expect(root.textContent).toContain("首次连接"));
    expect(invoke.mock.calls.some(([c]) => c === "authenticate")).toBe(false);
    root.querySelector<HTMLButtonElement>("form .primary")!.click();
    await vi.waitFor(() =>
      expect(root.textContent).toContain("fixture keychain unavailable"),
    );
    expect(root.querySelector("input[type=password]")).toBeTruthy();
    expect(localStorage.getItem(key)).toBe("verified");
  } finally {
    app.unmount();
    root.remove();
  }
});

test("editor verifies and stores only after the user confirms the pinned host, then connects in one call", async () => {
  localStorage.clear();
  invoke
    .mockReset()
    .mockImplementation(async (op) =>
      op === "probe" ? "editor-pin" : undefined,
    );
  const root = document.createElement("div");
  document.body.append(root);
  const app = createApp(App);
  app.mount(root);
  const click = async (sel: string) => {
    root.querySelector<HTMLButtonElement>(sel)!.click();
    await nextTick();
  };
  try {
    await click(".add-icon");
    const input = (selector: string, value: string) => {
      const field = root.querySelector<HTMLInputElement>(selector)!;
      field.value = value;
      field.dispatchEvent(new Event("input"));
    };
    input('.host-page input[placeholder="主机名或 IP"]', "example.invalid");
    input(".host-page input[autocomplete=off]", "demo");
    input(".host-page input[type=password]", "fixture-pass");
    await nextTick();
    await click(".save-credential");
    await vi.waitFor(() => expect(root.textContent).toContain("editor-pin"));
    expect(invoke.mock.calls.map((c) => c[0])).toEqual(["probe"]);
    await click(".save-credential");
    await vi.waitFor(() => expect(root.querySelector(".host-edit")).toBeNull());
    const saved = JSON.parse(localStorage.hosts)[0];
    expect(saved.stored).toBe(true);
    expect(invoke.mock.calls.at(-1)?.[1].profile.id).toEqual(saved.id);
    expect(JSON.stringify(localStorage)).not.toContain("fixture-pass");
    invoke.mockClear();
    await click(".row button");
    await vi.waitFor(() => expect(root.textContent).toContain("shell"));
    expect(invoke.mock.calls.map((c) => c[0])).toEqual(["authenticate"]);
    expect(invoke.mock.calls[0][1]).toMatchObject({
      source: "stored",
      password: "",
      profile: { pin: "editor-pin" },
    });
  } finally {
    app.unmount();
    root.remove();
  }
});

test("最近连接使用中文菜单，可重命名并确认删除",async()=>{
 localStorage.clear()
 localStorage.hosts=JSON.stringify([{id:"demo",name:"sample",host:"localhost",user:"alice",port:22,group:""}])
 localStorage.recent='["demo"]'
 invoke.mockImplementation(async op=>op==="storage_restore"?[]:undefined)
 const root=document.createElement("div")
 document.body.append(root)
 const app=createApp(App)
 app.mount(root)
 expect(root.querySelector(" .home-search input")).toBeTruthy()
 expect(root.querySelector(".home-logo")?.getAttribute("aria-label")).toBe("NestTerm")
 root.querySelector<HTMLButtonElement>('button[title="快速连接"]')!.click()
 await nextTick()
 const choose=async(label:string)=>{
 const event=new MouseEvent("contextmenu",{bubbles:true,cancelable:true})
 root.querySelector(".home-host")!.dispatchEvent(event)
 expect(event.defaultPrevented).toBe(true)
 await nextTick()
 Array.from(document.querySelectorAll<HTMLButtonElement>('[role="menuitem"]')).find(b=>b.textContent===label)!.click()
 await nextTick()
 }
 await choose("重命名")
 const name=root.querySelector<HTMLInputElement>("#rename-host")!
 name.value="新名称"
 name.dispatchEvent(new Event("input"))
 name.form!.dispatchEvent(new Event("submit",{cancelable:true}))
 await nextTick()
 expect(root.querySelector(".home-tree")?.textContent).toContain("新名称")
 await choose("删除主机")
 expect(JSON.parse(localStorage.hosts)).toHaveLength(1)
 Array.from(root.querySelectorAll("button")).find(b=>b.textContent?.includes("确认删除此主机"))!.click()
 await vi.waitFor(()=>expect(JSON.parse(localStorage.hosts)).toHaveLength(0))
 expect(localStorage.recent).toBe("[]")
 app.unmount()
 root.remove()
})

test("重启后首页按分组筛选并使用已固定指纹的系统凭据连接",async()=>{
  localStorage.clear()
  localStorage.hosts=JSON.stringify([{id:"fixture",name:"demo",group:"研发",host:"localhost",user:"alice",port:22,stored:true},{id:"other",name:"other",group:"测试",host:"localhost",user:"bob",port:22}])
  localStorage.setItem('["localhost",22]',"pin")
  invoke.mockReset().mockResolvedValue(undefined)
  const root=document.createElement("div")
  document.body.append(root)
  const app=createApp(App)
  app.mount(root)
  try{
    expect(root.querySelector(" .home-search input")).toBeTruthy()
    expect(root.querySelector(".home-logo")?.getAttribute("aria-label")).toBe("NestTerm")
    root.querySelector<HTMLButtonElement>('button[title="快速连接"]')!.click()
    await nextTick()
    const field=root.querySelector<HTMLInputElement>(".home-search input")!
    field.value="研发"
    field.dispatchEvent(new Event("input"))
    await nextTick()
    expect(root.querySelectorAll(".home-host")).toHaveLength(1)
    root.querySelector<HTMLButtonElement>(".home-host")!.click()
    await vi.waitFor(()=>expect(root.textContent).toContain("shell"))
    expect(invoke).toHaveBeenCalledWith("authenticate",expect.objectContaining({source:"stored",password:"",profile:expect.objectContaining({pin:"pin",id:"fixture"})}))
    expect(root.querySelector('input[type=password]')).toBeNull()
  }finally{app.unmount();root.remove()}
})

test("WebDAV 密码范围排除私钥、交互认证、代理、跳板和本地终端，不自动恢复已清除的凭据", async()=>{
  localStorage.clear();
  const rows=[
    {},{keyPath:"/fixture.key"},{interactive:true},{proxyHost:"proxy.test"},{jumpId:"0"},
    {protocol:"本地终端"},{protocol:"串口"},{stored:false},{stored:false}
  ].map((meta,i)=>({name:"demo"+i,id:String(i),host:"test"+i+".invalid",user:"demo",port:22,group:"",stored:true,...meta}));
  localStorage.hosts=JSON.stringify(rows);
  localStorage.setItem("password-forgotten:7","1");
  invoke.mockReset().mockImplementation(async(op,args)=>{
    if(op==="cloud_sync")return {etag:'"a"',data:JSON.stringify({version:1,hosts:[],rules:[]})};
    if(op==="sync_passwords")return {uploaded:1,restored:["8"],versions:{"8":"v1"},conflicts:{}};
  });
  const root=document.createElement("div");
  document.body.append(root);
  const app=createApp(App);
  app.mount(root);
  try{
    root.querySelector<HTMLButtonElement>(".prefs")!.click();
    await nextTick();
    [...root.querySelectorAll<HTMLButtonElement>(".categories button")].find(b=>b.textContent==="同步")!.click();
    await nextTick();
    async function fill(selector:string,v:string){
      const el=root.querySelector<HTMLInputElement>(selector)!;
      el.value=v;el.dispatchEvent(new Event("input"));await nextTick();
    }
    await fill("input[placeholder^=https]","https://example.invalid/");
    await fill("input[placeholder=用户名]","fixture");
    await fill("input[placeholder=应用密码]","temporary");
    root.querySelector<HTMLInputElement>(".sync-password input")!.click();
    await nextTick();
    expect(root.querySelectorAll(".cloud input[type=password]")).toHaveLength(1);
    root.querySelector<HTMLButtonElement>(".sync-actions button")!.click();
    await vi.waitFor(()=>expect(root.textContent).toContain("已接收 1 个"));
    const call=invoke.mock.calls.find(([op])=>op==="sync_passwords")!;
    expect(call[1].targets.map((t:any)=>t.profile.id)).toEqual(["0","8"]);
    expect(JSON.parse(localStorage.hosts).find((h:any)=>h.id==="8").stored).toBe(true);
    expect(localStorage.getItem('["test8.invalid",22]')).toBeNull();
    expect(call[1]).not.toHaveProperty("secret");
    expect(JSON.stringify(localStorage)).not.toContain("temporary");
  }finally{app.unmount();root.remove()}
});
