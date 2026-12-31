// @vitest-environment jsdom
import { createApp, nextTick } from "vue";
import { test, expect, vi, afterEach } from "vitest";
import { live, deliver } from "../sessions";
import CommandBar from "../CommandBar.vue";
import { names, palette, look, options } from "../appearance";
const target = (name: string) => ({
  name,
  write: vi.fn(async (s: string) => {}),
  focus: vi.fn(),
});
afterEach(() => {
  live.clear();
  localStorage.clear();
});
test("all palettes provide 16 ANSI colors and live appearance persists", async () => {
  expect(names.length).toBe(27);
  for (const n of names) {
    const p = palette(n);
    expect(Object.keys(p)).toHaveLength(21);
    for (const v of Object.values(p)) expect(v).toMatch(/^#[0-9a-f]{6}$/);
  }
  Object.assign(look, {
    mode: "custom",
    name: "Nord Light",
    size: 18,
    height: 1.4,
    font: "Menlo",
  });
  await nextTick();
  expect(options.value.theme).toEqual(palette("Nord Light"));
  expect(JSON.parse(localStorage.appearance).size).toBe(18);
});
test("replacing a transport invalidates the whole selection and control sequences are rejected", async () => {
  const a = target("a"),
    b = target("b");
  live.set("a", a);
  live.set("b", b);
  await expect(deliver([a, b], "pwd\nwhoami")).rejects.toThrow();
  live.set("b", target("b"));
  await expect(deliver([a, b], "pwd")).rejects.toThrow();
  expect(a.write).not.toHaveBeenCalled();
  expect(b.write).not.toHaveBeenCalled();
});
test("broadcast starts unselected, sends only to checked sessions and closes on loss", async () => {
  const a = target("a"),
    b = target("b"),
    c = target("a");
  live.set("a", a);
  live.set("b", b);
  live.set("c", c);
  const root = document.createElement("div");
  document.body.append(root);
  const app = createApp(CommandBar, { active: "a", order: ["a", "b", "c"] });
  const ui = app.mount(root) as unknown as { open: (s: string) => void };
  try {
    ui.open("sync");
    await nextTick();
    const checks = root.querySelectorAll<HTMLInputElement>(".targets input");
    expect([...checks].every((x) => !x.checked)).toBe(true);
    checks[0].click();
    await nextTick();
    checks[2].click();
    await nextTick();
    const input = root.querySelector<HTMLInputElement>(".sendline input")!;
    input.value = "uptime";
    input.dispatchEvent(new Event("input"));
    await nextTick();
    root.querySelector<HTMLButtonElement>(".sendline button")!.click();
    await nextTick();
    expect(a.write).toHaveBeenCalledWith("uptime\r");
    expect(c.write).toHaveBeenCalledOnce();
    expect(b.write).not.toHaveBeenCalled();
    live.delete("c");
    await nextTick();
    expect(root.querySelector(".command")).toBeNull();
    expect(localStorage.snippets).toBeUndefined();
  } finally {
    app.unmount();
    root.remove();
  }
});
test("reference themes use the same window and terminal base colors", () => {
  expect(palette("Dracula")).toMatchObject({ background: "#282935", foreground: "#eaeaea" });
  expect(palette("Termius Dark").background).toBe("#141729");
  expect(palette("GitHub Light").background).toBe("#f4f4f4");
});

test("Night Owl follows the reference cursor and ANSI palette", () => {
  expect(palette("Night Owl")).toMatchObject({
    background: "#011627",
    foreground: "#d6deeb",
    cursor: "#80a4c2",
    selectionBackground: "#80a4c2",
    green: "#22da6e",
    brightGreen: "#40fa8d",
    blue: "#82aaff",
    brightBlack: "#575656",
  });
});
