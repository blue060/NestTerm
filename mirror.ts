import {
  defaultMap,
  validatePreferences,
  type Preferences,
} from "./preferences";
import { validateRules, type Rule } from "./rules";
export type Address = {
  host: string;
  name: string;
  port: number;
  user: string;
  group: string;
};
export type Snapshot = Preferences & {
  version: 1;
  hosts: Address[];
  rules: Rule[];
};
export const addressId = (h: Pick<Address, "host" | "port" | "user">) =>
  JSON.stringify([h.host, h.port, h.user]);
const ruleId = (r: Rule) => JSON.stringify([r.text, r.caseSensitive, r.regex]);
const same = (a: unknown, b: unknown) =>
  JSON.stringify(a) === JSON.stringify(b);
export function decode(raw: string): Snapshot {
  const d = JSON.parse(raw);
  if (d?.version !== 1 || !Array.isArray(d.hosts) || d.hosts.length > 1000)
    throw Error("地址簿格式错误");
  const hosts = d.hosts.map(({ host, name, user, group, port }: Address) => {
    if (
      ![name, host, user, group].every(
        (s) =>
          typeof s === "string" && s.length <= 256 && !/[\x00-\x1f]/.test(s),
      ) ||
      !name ||
      !host ||
      !user ||
      !Number.isInteger(port) ||
      port < 1 ||
      port > 65535
    )
      throw Error("无效云端主机");
    return { name, host, port, user, group };
  });
  return {
    version: 1,
    hosts,
    rules: validateRules(d.rules),
    ...validatePreferences(d),
  };
}
export type Resolve = (
  key: string,
  local: unknown,
  remote: unknown,
) => "local" | "remote";
function reconcile<T>(
  base: T[],
  local: T[],
  remote: T[],
  key: (t: T) => string,
  remove: boolean,
  resolve?: Resolve,
) {
  const index = (rows: T[]) => {
    const m = new Map(rows.map((r) => [key(r), r]));
    if (m.size !== rows.length)
      throw Error("存在重复地址或规则，请先消除重复项");
    return m;
  };
  const a = index(base),
    b = index(local),
    c = index(remote);
  const keys = [...new Set([...a.keys(), ...b.keys(), ...c.keys()])];
  const result = new Map<string, T>();
  for (const k of keys) {
    const before = a.get(k),
      here = b.get(k),
      there = c.get(k);
    const deletion = before && (!here || !there) && !remove;
    const conflict =
      !same(here, there) && !same(here, before) && !same(there, before);
    let next = same(here, before) ? there : here;
    if (deletion || conflict) {
      if (!resolve)
        throw Error(
          deletion
            ? "检测到删除，未开启删除同步"
            : "同一项目在两端发生冲突，请人工合并",
        );
      const choice = resolve(k, here, there);
      next = choice === "local" ? here : there;
    }
    if (next) result.set(k, next);
  }
  const old = [...a.keys()].filter((k) => b.has(k) && c.has(k));
  const order = (m: Map<string, T>) =>
    [...m.keys()].filter((k) => a.has(k) && b.has(k) && c.has(k));
  let preferred = same(order(b), old) ? c : b;
  if (
    !same(order(b), old) &&
    !same(order(c), old) &&
    !same(order(b), order(c))
  ) {
    if (!resolve) throw Error("排序冲突");
    preferred =
      resolve("排序 " + key(base[0]), order(b), order(c)) === "local" ? b : c;
  }
  return [...new Set([...preferred.keys(), ...b.keys(), ...c.keys()])]
    .filter((k) => result.has(k))
    .map((k) => result.get(k)!);
}
export function combine(
  base: Snapshot,
  local: Snapshot,
  remote: Snapshot,
  remove: boolean,
  resolve?: Resolve,
): Snapshot {
  const hosts = reconcile(
    base.hosts,
    local.hosts,
    remote.hosts,
    addressId,
    remove,
    resolve,
  );
  if (hosts.length > 1000) throw Error("主机数量超限");
  const extra: Preferences = {};
  if (local.macros || remote.macros)
    extra.macros = reconcile(
      base.macros ?? [],
      local.macros ?? [],
      remote.macros ?? [],
      (m) => JSON.stringify([m.name, "macro"]),
      remove,
      resolve,
    );
  if (local.snippets || remote.snippets)
    extra.snippets = reconcile(
      base.snippets ?? [],
      local.snippets ?? [],
      remote.snippets ?? [],
      (s) => JSON.stringify([s.command, "snippet"]),
      remove,
      resolve,
    );
  if (local.keyboard && remote.keyboard) {
    const before = base.keyboard ?? defaultMap;
    const [map] = reconcile(
      [before],
      [local.keyboard],
      [remote.keyboard],
      () => JSON.stringify(["键盘", "keyboard"]),
      remove,
      resolve,
    );
    extra.keyboard = map;
  } else if (local.keyboard || remote.keyboard)
    extra.keyboard = local.keyboard ?? remote.keyboard;
  return {
    version: 1,
    hosts,
    rules: validateRules(
      reconcile(base.rules, local.rules, remote.rules, ruleId, remove, resolve),
    ),
    ...validatePreferences(extra),
  };
}
