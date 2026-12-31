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
