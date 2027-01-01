// @vitest-environment jsdom
import "fake-indexeddb/auto";
import { test, expect, vi } from "vitest";
import { createApp } from "vue";
import Files from "../Files.vue";
import { checkpoint, pending, forgetQueue, type RecordData } from "../queue";
const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke, Channel: class {} }));
const owner = "profile-A";
function mount() {
  const root = document.createElement("div");
  const app = createApp(Files, {
    tab: {
      owner,
      sid: crypto.randomUUID(),
      stored: true,
      retry: { pin: "verified" },
    },
    visible: true,
  });
  app.mount(root);
  return { root, app };
}
const job: RecordData = {
  uid: "a",
  owner,
  local: "/source",
  remote: "/target",
  upload: true,
  name: "a",
  total: 12,
  resume: false,
  external: null,
  phase: "started",
};
test("durable queue distinguishes waiting, paused, interrupted and external tasks and isolates profiles", async () => {
  await Promise.all([
    checkpoint("a", job),
    checkpoint("b", { ...job, uid: "b", name: "b", phase: "waiting" }),
    checkpoint("p", { ...job, uid: "p", phase: "paused" }),
    checkpoint("d", { ...job, uid: "d", external: "file" }),
    checkpoint("other", { ...job, uid: "other", owner: "other" }),
  ]);
  let calls: any[] = [];
  invoke.mockImplementation(async (cmd, data) => {
    if (cmd === "browse")
      return {
        path: data.remote ? "/target" : "/source",
        parent: "/",
        items: [],
      };
    if (cmd === "transfer") calls.push([data.name, data.resume]);
  });
  const { root, app } = mount();
  await vi.waitFor(() => expect(root.textContent).toContain("已完成"));
  await vi.waitFor(async () => expect((await pending(owner)).length).toBe(2));
  expect(calls).toEqual([
    ["a", true],
    ["b", false],
  ]);
  expect(root.textContent).toContain("已暂停");
  expect(root.textContent).toContain("重新拖入");
  app.unmount();
  await forgetQueue(owner);
  expect(await pending("other")).toHaveLength(1);
});
test.each(["暂停并保留进度", "取消传输"])("SFTP %s 请求失败保留任务，重试后再移除", async title => {
  await checkpoint("a", job);
  let stop!: () => void;
  let fail = true;
  invoke.mockReset().mockImplementation(async (op, data) => {
    if (op === "browse") return {path: "/target", parent: "/", items: []};
    if (op === "transfer") return new Promise((_, reject) => {
      stop = () => reject("已取消");
    });
    if (op === "stop_files" && data.key) {
      if (fail) throw Error("控制请求失败");
      stop();
    }
  });
  const { root, app } = mount();
  try {
    await vi.waitFor(() => expect(stop).toBeTypeOf("function"));
    root.querySelector<HTMLButtonElement>(`button[title="${title}"]`)!.click();
    await vi.waitFor(() => expect(root.textContent).toContain("控制请求失败"));
    expect(root.querySelector(".task")?.textContent).toContain("传输中");
    expect((await pending(owner))[0].phase).toBe("started");
    fail = false;
    root.querySelector<HTMLButtonElement>('button[title="取消传输"]')!.click();
    await vi.waitFor(async () => expect(await pending(owner)).toHaveLength(0));
    expect(root.textContent).toContain("已取消");
  } finally {
    app.unmount();
    await forgetQueue(owner);
  }
});

test("恢复失效目录后返回主目录，后台刷新保留正在输入的路径", async () => {
  localStorage.setItem("dirs:" + owner, JSON.stringify(["/gone", "/gone"]));
  await checkpoint("a", job);
  let finish!: () => void;
  invoke.mockReset().mockImplementation(async (op, data) => {
    if (op === "browse") {
      if (data.dir === "/gone") throw Error("不存在");
      return {path: data.remote ? "/remote" : "/home", parent: "/", items: []};
    }
    if (op === "sftp_check") return true;
    if (op === "transfer") return new Promise<void>(resolve => { finish = resolve; });
  });
  const { root, app } = mount();
  try {
    await vi.waitFor(() => expect(finish).toBeTypeOf("function"));
    const fields = root.querySelectorAll<HTMLInputElement>(".pane input[placeholder='输入路径后回车']");
    expect([...fields].map(f => f.value)).toEqual(["/home","/remote"]);
    fields[1].value = "/typing";
    fields[1].dispatchEvent(new Event("input"));
    finish();
    await vi.waitFor(() => expect(root.textContent).toContain("已完成"));
    expect(fields[1].value).toBe("/typing");
  } finally {
    app.unmount();
    await forgetQueue(owner);
    localStorage.removeItem("dirs:" + owner);
  }
});

test("broken connection performs one verified reconnect then resumes; permission denied remains failed", async () => {
  await checkpoint("a", job);
  let healthy = false,
    attempts = 0,
    repairs = 0;
  invoke.mockImplementation(async (cmd, data) => {
    if (cmd === "browse") return { path: "/target", parent: "/", items: [] };
    if (cmd === "transfer") {
      attempts++;
      if (!healthy) throw "socket";
      throw "permission denied";
    }
    if (cmd === "sftp_check") return healthy;
    if (cmd === "sftp_reconnect") {
      expect(data.profile.pin).toBe("verified");
      repairs++;
      healthy = true;
    }
  });
  const { root, app } = mount();
  await vi.waitFor(
    () => expect(root.textContent).toContain("permission denied"),
    { timeout: 4000 },
  );
  expect([attempts, repairs]).toEqual([2, 1]);
  await vi.waitFor(async () =>
    expect((await pending(owner))[0].phase).toBe("failed"),
  );
  app.unmount();
  await forgetQueue(owner);
});
