import { ref } from "vue";
import { library, type Macro, type Step } from "./macros";

export const bindings = {
  t: "新建标签",
  k: "快速连接",
  b: "显示或隐藏侧栏",
  n: "添加主机",
  l: "本地终端",
  j: "全局搜索",
};
export const defaultsKeys = Object.keys(bindings);
export const allowedKeys = "bdeghijklmnortuy".split("");
export type KeyMap = Record<string, string>;
export const defaultMap: KeyMap = Object.fromEntries(
  defaultsKeys.map((k) => [k, k]),
);
export const keyMap = ref<KeyMap>({
  ...defaultMap,
  ...JSON.parse(localStorage.bindings || "{}"),
});
export const saved = ref<string[]>(
  JSON.parse(localStorage.snippets || '["pwd","df -h","uptime"]'),
);
export const categories = ref<[string, string][]>(
  JSON.parse(localStorage.commandGroups || "[]"),
);
export type Snippet = { command: string; group: string };
export type Preferences = {
  macros?: Macro[];
  keyboard?: KeyMap;
  snippets?: Snippet[];
};
export type Options = {
  macros?: boolean;
  keyboard?: boolean;
  snippets?: boolean;
};

export function validateKeyboard(value: KeyMap): KeyMap {
  const letters = defaultsKeys.map((k) => value[k]);
  if (
    letters.some((v) => !allowedKeys.includes(v)) ||
    new Set(letters).size !== letters.length
  )
    throw Error("快捷键无效或重复");
  return Object.fromEntries(defaultsKeys.map((k) => [k, value[k]]));
}

function validatedList<T>(
  rows: T[],
  key: (row: T) => string,
  clean: (row: T) => T,
) {
  if (!Array.isArray(rows) || rows.length > 1000)
    throw Error("宏或代码片段格式或数量无效");
  const result = rows.map(clean);
  if (new Set(result.map(key)).size !== result.length)
    throw Error("宏名称或代码片段重复");
  return result;
}
export function validatePreferences(data: Preferences): Preferences {
  const value: Preferences = {};
  if (data.macros !== undefined)
    value.macros = validatedList(
      data.macros,
      (m) => m.name,
      ({ name, steps }) => {
        if (
          typeof name !== "string" ||
          !name.trim() ||
          name.length > 64 ||
          !Array.isArray(steps) ||
          !steps.length ||
          steps.length > 2048
        )
          throw Error("宏格式无效");
        let length = 0;
        return {
          name,
          steps: steps.map(({ wait, data }: Step) => {
            if (
              typeof data !== "string" ||
              !data ||
              (length += data.length) > 16384 ||
              !Number.isInteger(wait) ||
              wait < 0 ||
              wait > 30000
            )
              throw Error("宏步骤无效");
            return { wait, data };
          }),
        };
      },
    );
  if (data.keyboard !== undefined)
    value.keyboard = validateKeyboard(data.keyboard);
  if (data.snippets !== undefined)
    value.snippets = validatedList(
      data.snippets,
      (s) => s.command,
      ({ command, group }) => {
        if (
          typeof command !== "string" ||
          !command.trim() ||
          command.length > 16384 ||
          /[\x00-\x1f]/.test(command) ||
          typeof group !== "string" ||
          group.length > 256
        )
          throw Error("代码片段无效");
        return { command, group };
      },
    );
  return value;
}
export function preferences(range: Options): Preferences {
  const result: Preferences = {};
  if (range.macros) result.macros = library.value;
  if (range.keyboard) result.keyboard = keyMap.value;
  if (range.snippets) {
    const groups = new Map(categories.value);
    result.snippets = saved.value.map((command) => ({
      command,
      group: groups.get(command) || "",
    }));
  }
  return result;
}
export function applyPreferences(data: Preferences, range: Options) {
  if (range.macros && data.macros) {
    localStorage.macros = JSON.stringify(data.macros);
    library.value = data.macros;
  }
  if (range.keyboard && data.keyboard) {
    localStorage.bindings = JSON.stringify(data.keyboard);
    keyMap.value = data.keyboard;
  }
  if (range.snippets && data.snippets) {
    const commands = data.snippets.map((s) => s.command);
    const groups = data.snippets
      .filter((s) => s.group)
      .map<[string, string]>((s) => [s.command, s.group]);
    localStorage.snippets = JSON.stringify(commands);
    localStorage.commandGroups = JSON.stringify(groups);
    saved.value = commands;
    categories.value = groups;
  }
}
