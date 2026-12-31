import { watch, toRaw } from "vue";
import type { Terminal, IMarker, IBufferLine } from "@xterm/xterm";
import { rules, ruleWarning } from "./rules";

// Match offsets count UTF-16 units, decorations use terminal columns.
export function columns(line: IBufferLine, a: number, b: number) {
  let x = 0,
    end = 0,
    start = 0;
  for (let col = 0; col < line.length; col++) {
    const cell = line.getCell(col);
    if (!cell || !cell.getWidth()) continue;
    if (x <= a) start = col;
    x += cell.getChars().length || 1;
    end = col + cell.getWidth();
    if (x >= b) break;
  }
  return [start, end - start];
}
export function highlight(term: Terminal, visible: () => boolean) {
  let markers: IMarker[] = [],
    worker: Worker | undefined,
    timer = 0,
    deadline = 0,
    writing = false,
    again = false;
  const clear = () => {
    for (const m of markers) m.dispose();
    markers = [];
  };
  const stop = () => {
    worker?.terminate();
    worker = undefined;
    clearTimeout(timer);
    clearTimeout(deadline);
    writing = again = false;
    timer = 0;
    clear();
  };
  const fail = () => {
    stop();
    ruleWarning.value = "匹配超时或失败，请简化正则并重新保存";
  };
  function queue() {
    if (!visible() || !rules.value.length || ruleWarning.value || timer) return;
    if (writing) {
      again = true;
      return;
    }
    timer = window.setTimeout(scan, 90);
  }
  function scan() {
    timer = 0;
    const patterns = toRaw(rules.value).filter((r) => r.enabled);
    if (!visible() || !patterns.length) return;
    const buf = term.buffer.active,
      top = buf.viewportY;
    const lines = Array.from(
      { length: Math.min(160, term.rows) },
      (_, i) =>
        buf
          .getLine(top + i)
          ?.translateToString(true)
          .slice(0, 2048) || "",
    );
    worker ??= new Worker(new URL("./highlight.worker.ts", import.meta.url), {
      type: "module",
    });
    writing = true;
    worker.onerror = fail;
    deadline = window.setTimeout(fail, 600);
    worker.onmessage = ({ data }: { data: number[][] }) => {
      clearTimeout(deadline);
      writing = false;
      clear();
      if (visible() && buf === term.buffer.active && top === buf.viewportY) {
        for (const [i, a, b, j] of data) {
          const line = buf.getLine(top + i);
          if (!line || line.translateToString(true).slice(0, 2048) !== lines[i])
            continue;
          const marker = term.registerMarker(top + i - buf.baseY - buf.cursorY);
          if (!marker) continue;
          const [x, width] = columns(line, a, b);
          markers.push(marker);
          term.registerDecoration({
            marker,
            x,
            width,
            foregroundColor: patterns[j].fg,
            backgroundColor: patterns[j].bg,
          });
        }
      }
      if (again) {
        again = false;
        queue();
      }
    };
    worker.postMessage({ lines, patterns });
  }
  const unwatch = watch(
    [visible, rules],
    () => {
      stop();
      queue();
    },
    { immediate: true },
  );
  const events = [
    term.onScroll?.(queue),
    term.onWriteParsed?.(queue),
    term.onResize?.(queue),
  ];
  return () => {
    unwatch();
    stop();
    events.forEach((e) => e?.dispose());
  };
}
