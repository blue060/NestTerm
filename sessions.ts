import { shallowReactive } from "vue";
export interface Target {
  name: string;
  search?: () => void;
  logger?: {
    enabled: boolean;
    read: () => string;
    clear: () => void;
    toggle: () => void;
  };
  write: (s: string) => Promise<void>;
  focus: () => void;
}
export const live = shallowReactive(new Map<string, Target>());
export async function deliver(targets: Target[], line: string) {
  if (!targets.length || targets.some((t) => ![...live.values()].includes(t)))
    throw Error("连接已变更，请重新选择会话");
  if (!line.trim() || /[\x00-\x1f\x7f\u2028\u2029]/.test(line))
    throw Error("请输入单行命令");
  const results = await Promise.allSettled(
    targets.map((t) => t.write(line + "\r")),
  );
  const failed = targets.filter((_, i) => results[i].status === "rejected");
  if (failed.length)
    throw Error("发送失败，请检查会话 " + failed.map((t) => t.name).join("、"));
}
