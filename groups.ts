export const normalize = (path: string) =>
  path
    .split("/")
    .map((s) => s.trim())
    .filter(Boolean)
    .join("/");
export function groupsFor<
  T extends {
    name: string;
    host: string;
    user: string;
    tags?: string;
    group: string;
  },
>(hosts: T[], search: string, folded: Set<string>) {
  const query = search.trim().toLowerCase();
  const nodes = new Map<
    string,
    {
      g: string;
      depth: number;
      label: string;
      list: T[];
      count: number;
      closed: boolean;
    }
  >();
  for (const host of hosts) {
    if (
      ![host.name, host.host, host.user, host.tags, host.group]
        .join(" ")
        .toLowerCase()
        .includes(query)
    )
      continue;
    const parts = host.group ? host.group.split("/") : [""];
    for (let i = 0; i < parts.length; i++) {
      const g = parts.slice(0, i + 1).join("/");
      if (!nodes.has(g))
        nodes.set(g, {
          g,
          depth: i,
          label: parts[i] || "未分组",
          list: [],
          count: 0,
          closed: !query && folded.has(g),
        });
      const node = nodes.get(g)!;
      node.count++;
      if (node.closed) break;
      if (i === parts.length - 1) node.list.push(host);
    }
  }
  return [...nodes.values()].sort((a, b) => {
    const x = a.g.split("/"),
      y = b.g.split("/");
    for (let i = 0; i < Math.min(x.length, y.length); i++) {
      if (x[i] !== y[i]) return x[i] < y[i] ? -1 : 1;
    }
    return x.length - y.length;
  });
}
