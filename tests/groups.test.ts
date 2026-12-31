import { test, expect } from "vitest";
import { groupsFor, normalize } from "../groups";
test("legacy, nested and ungrouped hosts retain hierarchy and search opens ancestors", () => {
  const paths = [
    "",
    "生产",
    "生产 / 上海 / 库 A",
    "生产/上海/库 B",
    "生产备份",
    "开发",
  ];
  const hosts = paths.map((path, i) => ({
    name: "node" + i,
    group: normalize(path),
    host: "localhost",
    user: "fixture",
  }));
  const tree = groupsFor(hosts, "", new Set());
  const index = tree.findIndex((n) => n.g === "生产");
  expect(
    tree
      .slice(index, index + 4)
      .map((n) => [n.label, n.depth, n.count, n.list.length]),
  ).toEqual([
    ["生产", 0, 3, 1],
    ["上海", 1, 2, 0],
    ["库 A", 2, 1, 1],
    ["库 B", 2, 1, 1],
  ]);
  expect(tree[0].label).toBe("未分组");
  const folded = new Set(["生产"]);
  expect(groupsFor(hosts, "", folded).flatMap((n) => n.list)).toHaveLength(3);
  expect(groupsFor(hosts, "node3", folded).map((n) => n.label)).toEqual([
    "生产",
    "上海",
    "库 B",
  ]);
});
