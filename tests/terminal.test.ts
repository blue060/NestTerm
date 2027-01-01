// @vitest-environment jsdom
import { test, expect, vi } from "vitest";
import { createApp, nextTick } from "vue";
import Shell from "../Shell.vue";
const mock = vi.hoisted(() => ({
  grid: null as {cols:number; rows:number} | null,
  invoke: vi.fn(),
  key: vi.fn(),
  fit: vi.fn(),
  paste: vi.fn(),
}));
vi.mock("@tauri-apps/api/core", () => ({
  invoke: mock.invoke,
  Channel: class {},
}));
vi.mock("@xterm/addon-fit", () => ({
  FitAddon: class {
    fit = mock.fit;
  },
}));
vi.mock("@xterm/xterm", () => ({
  Terminal: class {
    constructor() { mock.grid = this; }
    cols = 80;
    rows = 24;
    loadAddon() {}
    open() {}
    focus() {}
    onData() {}
    onResize() {}
    writeln() {}
    dispose() {}
    reset() {}
    paste = mock.paste;
    hasSelection() {
      return true;
    }
    getSelection() {
      return "sample";
    }
    write(_: unknown, ack: () => void) {
      ack();
    }
    attachCustomKeyEventHandler(fn: any) {
      mock.key = fn;
    }
  },
}));
test("report the latest grid when the pane changes during SSH startup", async () => {
  vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} });
  let first!: () => void;
  mock.invoke.mockReset().mockImplementation(async (op, args) => {
    if (op !== "connect") return;
    first = () => args.out.onmessage(new ArrayBuffer(1));
    return new Promise(() => {});
  });
  const app = createApp(Shell, {
    tab: {name:"test",sid:"resized",stored:false,retry:null},
    visible:true,
  });
  try {
    app.mount(document.createElement("div"));
    Object.assign(mock.grid!, {cols:66,rows:18});
    first();
    expect(mock.invoke).toHaveBeenCalledWith("control",
      expect.objectContaining({id:"resized",size:[66,18]}));
  } finally {
    app.unmount();
    mock.invoke.mockClear();
    vi.unstubAllGlobals();
  }
});
test("reverse tab, retry after transport loss, no input replay and stop on changed pin", async () => {
  vi.useFakeTimers();
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe() {}
      disconnect() {}
    },
  );
  let fail!: (reason: string) => void;
  const attempts: any[] = [];
  mock.invoke.mockImplementation(async (op, args) => {
    if (op !== "connect") return;
    attempts.push(args);
    if (attempts.length === 1) {
      args.out.onmessage(new ArrayBuffer(1));
      return new Promise((_, reject) => {
        fail = reject;
      });
    }
    if (attempts.length === 2) throw "无法连接服务器";
    throw "停止重连 主机指纹已改变";
  });
  const root = document.createElement("div");
  const app = createApp(Shell, {
    tab: {
      name: "test",
      sid: "initial",
      stored: true,
      retry: { pin: "fixture" },
    },
    visible: true,
  });
  app.mount(root);
  for (const type of ["keydown", "keyup"]) {
    const e = new KeyboardEvent(type, {
      shiftKey: true,
      key: "Tab",
      cancelable: true,
    });
    mock.key(e);
    expect(e.defaultPrevented).toBe(type === "keydown");
  }
  const clipboard = {
    writeText: vi.fn(async () => {}),
    readText: vi.fn(async () => "sample"),
  };
  vi.stubGlobal("navigator", { clipboard });
  for (let i = 0; i < 1000; i++)
    for (const key of ["c", "v"]) {
      const e = new KeyboardEvent("keydown", {
        ctrlKey: true,
        shiftKey: true,
        key,
        cancelable: true,
        repeat: i % 2 === 1,
      });
      mock.key(e);
      expect(e.defaultPrevented).toBe(true);
    }
  await Promise.resolve();
  expect(clipboard.writeText).toHaveBeenCalledTimes(500);
  expect(mock.paste).toHaveBeenCalledTimes(500);
  fail("disconnect");
  await vi.advanceTimersByTimeAsync(1999);
  expect(attempts.length).toBe(1);
  await vi.advanceTimersByTimeAsync(1);
  expect(attempts[1].retry.pin).toBe("fixture");
  expect(attempts[1].id).not.toBe("initial");
  await vi.advanceTimersByTimeAsync(60000);
  await nextTick();
  expect(attempts.length).toBe(3);
  expect(root.textContent).toContain("连接已关闭");
  expect(
    mock.invoke.mock.calls.filter(([, a]) => a.data).map(([, a]) => a.data),
  ).toEqual(["\x1b[Z"]);
  app.unmount();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});
