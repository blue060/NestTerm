import type { Rule } from "./rules";
export function matches(lines: string[], rules: Rule[]) {
  const hits: number[][] = [];
  const patterns = rules.map(
    (r) =>
      new RegExp(
        r.regex ? r.text : r.text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"),
        r.caseSensitive ? "gu" : "giu",
      ),
  );
  for (const [i, line] of lines.entries()) {
    const used = new Uint8Array(line.length);
    for (const [j, p] of patterns.entries()) {
      for (const m of line.matchAll(p)) {
        const a = m.index!,
          b = a + m[0].length;
        if (a === b || used.subarray(a, b).some(Boolean)) continue;
        used.fill(1, a, b);
        hits.push([i, a, b, j]);
        if (hits.length >= 300) return hits;
      }
    }
  }
  return hits;
}
