<script setup lang="ts">
import { computed, ref } from "vue";
import { rules, applyRules, ruleWarning, type Rule } from "./rules";
import { X, Trash2, Plus, ChevronUp } from "lucide-vue-next";
const emit = defineEmits(["close"]);
const draft = ref<Rule[]>(rules.value.map((r) => ({ ...r })));
const groups = computed(() =>
  Array.from(new Set(draft.value.map((r) => r.group).filter(Boolean))),
);
function toggle(name: string | undefined) {
  const members = draft.value.filter((r) => r.group === name);
  const enable = members.some((r) => !r.enabled);
  members.forEach((r) => (r.enabled = enable));
}
const msg = ref(ruleWarning.value);
function add(text = "", bg = "#814145") {
  draft.value.push({
    text,
    caseSensitive: false,
    regex: false,
    enabled: true,
    fg: "#ffffff",
    bg,
  });
}
function save() {
  try {
    applyRules(draft.value);
    emit("close");
  } catch (e) {
    msg.value = String(e);
  }
}
</script>
<template>
  <div class="studio">
    <header>
      关键词高亮<button @click="emit('close')"><X /></button>
    </header>
    <section>
      <div class="tools-row">
        <button @click="add()"><Plus />添加规则</button
        ><button
          v-if="!draft.length"
          @click="
            add('ERROR');
            add('WARN', '#87570d');
            add('SUCCESS', '#236449');
          "
        >
          添加日志示例
        </button>
      </div>
      <div class="tools-row" v-if="groups.length">
        <small>整组开关</small
        ><button
          v-for="group in groups"
          :key="group"
          @click="toggle(group)"
          :aria-pressed="
            draft.filter((r) => r.group === group).every((r) => r.enabled)
          "
        >
          {{ group }}
        </button>
      </div>
      <small
        >上方规则优先。Aa 区分大小写，.* 使用正则。颜色依次为文字和背景。</small
      >
      <div v-for="(r, i) in draft" :key="i" class="tools-row rule">
        <input type="checkbox" v-model="r.enabled" title="启用" /><input
          type="text"
          maxlength="32"
          placeholder="分组"
          style="width: 76px; flex: none"
          v-model="r.group"
        /><input
          maxlength="96"
          v-model="r.text"
          placeholder="关键词或表达式"
        /><button
          title="区分大小写"
          :aria-pressed="r.caseSensitive"
          @click="r.caseSensitive = !r.caseSensitive"
        >
          Aa</button
        ><button
          title="正则"
          :aria-pressed="r.regex"
          @click="r.regex = !r.regex"
        >
          .*</button
        ><input type="color" v-model="r.fg" title="文字" /><input
          type="color"
          v-model="r.bg"
          title="背景"
        /><span :style="{ color: r.fg, background: r.bg }">示例</span
        ><button
          :disabled="!i"
          title="提高优先级"
          @click="draft.splice(i - 1, 0, ...draft.splice(i, 1))"
        >
          <ChevronUp /></button
        ><button title="移除" @click="draft.splice(i, 1)"><Trash2 /></button>
      </div>
    </section>
    <div class="host-end">
      <span>{{ msg }}</span><button @click="emit('close')">取消</button
      ><button class="primary" @click="save">应用到全部终端</button>
    </div>
  </div>
</template>
