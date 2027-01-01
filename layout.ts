export type Tree = string | Branch;
export type Branch = { a: Tree; b: Tree; rows: boolean; ratio: number };
export function mapTree(t: Tree, f: (id: string) => string): Tree {
  if (typeof t === "string") return f(t);
  const a = mapTree(t.a, f),
    b = mapTree(t.b, f);
  return !a ? b : !b ? a : { ...t, a, b };
}
export function leaves(t: Tree): string[] {
  return typeof t === "string"
    ? t
      ? [t]
      : []
    : [...leaves(t.a), ...leaves(t.b)];
}
export function divide(t: Tree, id: string, next: string, rows: boolean): Tree {
  if (typeof t === "string")
    return t === id ? { a: id, b: next, rows, ratio: 50 } : t;
  return {
    ...t,
    a: divide(t.a, id, next, rows),
    b: divide(t.b, id, next, rows),
  };
}
// Constrain the rendered layout, retaining the preferred ratios for wider windows.
export function geometry(t: Tree, width = 0, height = 0) {
  const minimum = new Map<Tree, {w:number; h:number}>();
  function measure(node: Tree): {w:number; h:number} {
    let size = { w: 186, h: 180 };
    if (typeof node !== "string") {
      const a = measure(node.a), b = measure(node.b);
      size = node.rows
        ? {w: Math.max(a.w,b.w), h: a.h+b.h}
        : {w: a.w+b.w, h: Math.max(a.h,b.h)};
    }
    minimum.set(node, size);
    return size;
  }
  measure(t);
  const panes = new Map<string, Record<string, string>>(),
    bars: {
      path: string;
      node: Branch;
      ratio: number;
      style: Record<string, string>;
      x: number;
      y: number;
      w: number;
      h: number;
    }[] = [];
  function walk(
    node: Tree,
    x: number,
    y: number,
    w: number,
    h: number,
    path: string,
  ) {
    const box = {
      left: x + "%",
      top: y + "%",
      width: w + "%",
      height: h + "%",
    };
    if (typeof node === "string") {
      panes.set(node, box);
      return;
    }
    const axis = node.rows ? "h" : "w";
    const available = (node.rows ? height*h : width*w) / 100;
    const first = minimum.get(node.a)![axis], second = minimum.get(node.b)![axis];
    const f = !available ? node.ratio / 100
      : available <= first + second ? first / (first + second)
      : Math.max(first / available, Math.min(1 - second / available, node.ratio / 100));
    const dx = node.rows ? 0 : w * f,
      dy = node.rows ? h * f : 0;
    const style = node.rows
      ? {
          ...box,
          top: y + dy + "%",
          height: "5px",
          transform: "translateY(-50%)",
          cursor: "row-resize",
        }
      : {
          ...box,
          left: x + dx + "%",
          width: "5px",
          transform: "translateX(-50%)",
          cursor: "col-resize",
        };
    bars.push({ node, ratio: f * 100, path, style, x, y, w, h });
    walk(node.a, x, y, dx || w, dy || h, path + "a");
    walk(node.b, x + dx, y + dy, w - dx, h - dy, path + "b");
  }
  walk(t, 0, 0, 100, 100, "");
  return { panes, bars };
}
