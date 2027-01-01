import { test, expect } from "vitest";
import { divide, geometry, leaves, mapTree } from "../layout";
test("nested splits share scarce space and recover their preferred ratios", () => {
  const tree = divide("a", "a", "b", false);
  const nested = divide(tree, "b", "c", false);
  if (typeof nested === "string") throw Error("no split");
  nested.ratio = 80;
  expect(geometry(nested, 450, 500).bars[0].ratio).toBeCloseTo(100 / 3);
  expect(geometry(nested, 800, 500).bars[0].ratio).toBeCloseTo(53.5);
  expect(geometry(nested, 2000, 500).bars[0].ratio).toBe(80);
  nested.rows = true;
  expect(geometry(nested, 800, 400).bars[0].ratio).toBeCloseTo(55);
});
test("nested rows and columns partition the stage; removing a leaf promotes its sibling", () => {
  const tree = divide(
    divide(divide("a", "a", "b", false), "a", "c", true),
    "c",
    "d",
    false,
  );
  expect(leaves(tree)).toEqual(["a", "c", "d", "b"]);
  const { panes, bars } = geometry(tree);
  expect(bars).toHaveLength(3);
  expect(panes.get("d")).toEqual({
    left: "25%",
    top: "50%",
    width: "25%",
    height: "50%",
  });
  expect(
    geometry(mapTree(tree, (k) => (k === "c" ? "" : k))).panes.get("d")?.width,
  ).toBe("50%");
  expect(mapTree(tree, (k) => (k === "b" ? k : ""))).toBe("b");
});
