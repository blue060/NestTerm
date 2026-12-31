import { ref } from "vue";
export type Rule = {
  group?: string;
  text: string;
  caseSensitive: boolean;
  regex: boolean;
  enabled: boolean;
  fg: string;
  bg: string;
};
export const rules = ref<Rule[]>(JSON.parse(localStorage.rules || "[]"));
export const ruleWarning = ref("");
export function validateRules(value: unknown): Rule[] {
  if (!Array.isArray(value) || value.length > 32) throw Error("最多 32 条规则");
  return value.map((r) => {
    if (
      typeof r?.text !== "string" ||
      !r.text.trim() ||
      r.text.length > 96 ||
      ![r.fg, r.bg].every(
        (c) => typeof c === "string" && /^#[0-9a-f]{6}$/i.test(c),
      )
    )
      throw Error("请检查关键词与颜色");
    if (r.regex) new RegExp(r.text, "u");
    return {
      ...(typeof r.group === "string" && r.group.trim()
        ? { group: r.group.trim().slice(0, 32) }
        : {}),
      text: r.text,
      fg: r.fg,
      bg: r.bg,
      enabled: !!r.enabled,
      caseSensitive: !!r.caseSensitive,
      regex: !!r.regex,
    };
  });
}
export function applyRules(value: unknown) {
  const clean = validateRules(value);
  localStorage.rules = JSON.stringify(clean);
  ruleWarning.value = "";
  rules.value = clean;
}
