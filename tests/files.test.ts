// @vitest-environment jsdom
import { createApp, nextTick } from "vue";
import { test, expect, vi } from "vitest";
import Files from "../Files.vue";
const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke, Channel: class {} }));
test("crossing local pane does not access files or IPC; drop queues once and cancellation stops both jobs", async () => {
  let finish: () => void;
  invoke.mockImplementation(async (op, p) => {
    if (op === "browse")
      return {
        path: p.remote ? "/dest" : "/local",
        parent: "/",
        items: [["demo", false, 2]],
      };
    if (op === "transfer") {
      await p.progress.onmessage([0, 2, true]);
      await new Promise<void>((resolve) => {
        finish = resolve;
      });
      throw "已取消";
    }
    if (op === "stop_files") finish?.();
  });
  const root = document.createElement("div");
  const app = createApp(Files, { tab: { sid: "fixture" }, visible: true });
  app.mount(root);
  await vi.waitFor(() =>
    expect(root.querySelectorAll(".entry")).toHaveLength(2),
  );
  const [local, remote] = root.querySelectorAll(".pane");
  invoke.mockClear();
  const read = vi.fn(async () => new ArrayBuffer(2));
  const get = vi.fn(() =>
    ["a", "b"].map((name) => ({
      name,
      size: 2,
      slice: () => ({ arrayBuffer: read }),
    })),
  );
  function event(el: Element, type: string) {
    const e = new Event(type, { bubbles: true, cancelable: true });
    Object.defineProperty(e, "dataTransfer", {
      value: {
        get files() {
          return get();
        },
      },
    });
    el.dispatchEvent(e);
  }
  for (let i = 0; i < 2000; i++) event(i % 2 ? local : remote, "dragover");
  event(local, "drop");
  expect(get).not.toHaveBeenCalled();
  expect(invoke).not.toHaveBeenCalled();
  event(remote, "drop");
  await vi.waitFor(() =>
    expect(root.querySelectorAll(".task")).toHaveLength(2),
  );
  expect(get).toHaveBeenCalledTimes(1);
  expect(read).toHaveBeenCalledTimes(1);
  expect(invoke.mock.calls.filter(([op]) => op === "chunk")).toHaveLength(1);
  const [active, queued] = root.querySelectorAll<HTMLButtonElement>(
    ".task button[title=取消传输]",
  );
  queued.click();
  active.click();
  await nextTick();
  await vi.waitFor(() =>
    expect(root.textContent?.match(/已取消/g)).toHaveLength(2),
  );
  expect(invoke.mock.calls.filter(([op]) => op === "transfer")).toHaveLength(1);
  app.unmount();
});
test("directory drop enumerates only on release and preserves empty folders across batches", async () => {
  invoke.mockReset();
  invoke.mockImplementation(async (op, p) => {
    if (op === "browse")
      return { path: p.remote ? "/dest" : "/local", parent: "/", items: [] };
  });
  const root = document.createElement("div");
  const app = createApp(Files, { tab: { sid: "fixture" }, visible: true });
  app.mount(root);
  await vi.waitFor(() =>
    expect(root.querySelectorAll(".pane")).toHaveLength(2),
  );
  const remote = root.querySelectorAll(".pane")[1];
  const entries = [
    [
      {
        name: "empty",
        isDirectory: true,
        createReader: () => ({ readEntries: (ok: any) => ok([]) }),
      },
    ],
    [
      {
        name: "sample",
        isFile: true,
        file: (ok: any) => ok(new File(["sample"], "sample")),
      },
    ],
    [],
  ];
  const enumerate = vi.fn((ok: any) => ok(entries.shift()));
  const dataTransfer = {
    files: [{ name: "folder" }],
    items: [
      {
        kind: "file",
        webkitGetAsEntry: () => ({
          isDirectory: true,
          name: "folder",
          createReader: () => ({ readEntries: enumerate }),
        }),
      },
    ],
  };
  for (const op of ["dragover", "drop"]) {
    expect(enumerate).not.toHaveBeenCalled();
    const e = new Event(op, { bubbles: true, cancelable: true });
    Object.defineProperty(e, "dataTransfer", { value: dataTransfer });
    remote.dispatchEvent(e);
  }
  await vi.waitFor(() => expect(root.textContent).toContain("已完成"));
  expect(enumerate).toHaveBeenCalledTimes(3);
  expect(
    invoke.mock.calls.filter(([op]) => op === "manage").map(([, p]) => p.name),
  ).toEqual(["folder", "empty"]);
  expect(invoke.mock.calls.find(([op]) => op === "transfer")?.[1].remote).toBe(
    "/dest/folder",
  );
  app.unmount();
});
