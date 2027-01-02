<script setup lang="ts">
import {
  automatic,
  startSync,
  stopSync,
  syncStatus,
  syncNow,
  syncing,
  completed,
  lastSync,
  lastAccount,
  selectRange,
  syncPasswords,
  syncKeys,
  metadata,
  type Range,
  type Decisions,
  type PasswordHooks,
} from "./sync";
import { preferences, applyPreferences } from "./preferences";
import { decode, combine, type Snapshot } from "./mirror";
import { computed, onBeforeUnmount, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { CloudDownload, CloudUpload, RefreshCw } from "lucide-vue-next";
import { rules, validateRules, applyRules, type Rule } from "./rules";
const props = defineProps<{
  addresses: () => unknown[];
  passwords?: PasswordHooks;
  merge: (items: unknown[]) => void;
  reconcile?: (items: import("./mirror").Address[]) => void;
}>();
const autoDelete = ref(false);
const deletes = ref(false),
  baseline = ref("");
const service = ref("webdav");
const url = ref<string>(localStorage.webdavUrl || ""),
  user = ref(localStorage.webdavUser || ""),
  token = ref(""),
  secret = ref(""),
  msg = ref(""),
  busy = ref(false),
  etag = ref(""),
  confirm = ref(false);
const policy = ref(localStorage.syncPolicy === "change" ? "change" : "manual");
const hostScope = ref(localStorage.syncHosts !== "false");
const ruleScope = ref(localStorage.syncRules !== "false");
const passwordScope = ref(
  localStorage.syncPasswords === "true" && hostScope.value,
);
const extra = ref({
  keys: localStorage.syncKeys === "true",
  macros: localStorage.syncMacros === "true",
  keyboard: localStorage.syncKeyboard === "true",
  snippets: localStorage.syncSnippets === "true",
});
watch(
  extra,
  (v) => {
    localStorage.syncKeys = String(v.keys);
    localStorage.syncMacros = String(v.macros);
    localStorage.syncKeyboard = String(v.keyboard);
    localStorage.syncSnippets = String(v.snippets);
  },
  { deep: true },
);
const includePasswords = computed(
  () =>
    service.value === "webdav" &&
    passwordScope.value &&
    hostScope.value &&
    !!props.passwords,
);
const passwordConflicts = ref<{ id: string; label: string; version: string }[]>(
  [],
);
const sides = ref<Record<string, string>>({});
const range = computed<Range>(() =>
  service.value === "webdav"
    ? { hosts: hostScope.value, rules: ruleScope.value, ...extra.value }
    : { hosts: true, rules: true },
);
watch(policy, (v) => {
  localStorage.syncPolicy = v;
  if (automatic.value && v === "manual") stopSync();
});
watch(hostScope, (v) => {
  localStorage.syncHosts = String(v);
  if (!v) passwordScope.value = false;
});
watch(ruleScope, (v) => (localStorage.syncRules = String(v)));
watch(passwordScope, (v) => {
  localStorage.syncPasswords = String(v);
});
const preview = ref<Snapshot>();
const previewTag = ref("");
watch(service, () => {
  url.value = service.value === "webdav" ? localStorage.webdavUrl || "" : "";
  user.value = service.value === "webdav" ? localStorage.webdavUser || "" : "";
  token.value = "";
  secret.value = "";
  etag.value = "";
  preview.value = undefined;
});
watch([url, user, policy, service, range], () => {
  autoDelete.value = false;
});
watch([url, user, secret, token, range, passwordScope], () => {
  passwordConflicts.value = [];
  sides.value = {};
  deletes.value = false;
  baseline.value = "";
  preview.value = undefined;
  etag.value = "";
  confirm.value = false;
  msg.value = "";
});
const source = ref(""),
  previous = ref(""),
  choices = ref<Record<string, string>>({});
function snapshot(selected = range.value, addresses = props.addresses) {
  return JSON.stringify({
    version: 1,
    hosts: selected.hosts ? addresses() : [],
    rules: selected.rules ? rules.value : [],
    ...preferences(selected),
  });
}
function checkpoint() {
  const key =
    "mirror:" + JSON.stringify([service.value, url.value, user.value]);
  const enabled = range.value;
  const load = () => localStorage.getItem(key) || "";
  return {
    load,
    save: (raw: string) => {
      const prior = load();
      localStorage.setItem(
        key,
        JSON.stringify(
          selectRange(decode(raw), enabled, prior ? decode(prior) : undefined),
        ),
      );
    },
  };
}
function describe(item: unknown) {
  if (!item) return "已删除";
  if (Array.isArray(item))
    return item.map((id) => JSON.parse(id)[0]).join(" → ");
  if (typeof item === "object") {
    if ("steps" in item && "name" in item)
      return (
        String(item.name) + " · " + (item.steps as unknown[]).length + " 步"
      );
    if ("command" in item && "group" in item)
      return "分组 " + (item.group || "未分组");
    if ("t" in item) return Object.values(item).join(" / ").toUpperCase();
  }
  const row = item as Rule & import("./mirror").Address;
  if (row.host) return row.name + " · " + (row.group || "未分组");
  return [row.text, row.group, row.enabled ? "启用" : "停用", row.fg, row.bg]
    .filter(Boolean)
    .join(" · ");
}
function title(id: string) {
  if (id.startsWith("排序 ")) return "列表顺序";
  const [name, port, user] = JSON.parse(id);
  if (port === "keyboard") return "键盘快捷键";
  if (port === "macro") return "宏 " + name;
  if (port === "snippet") return "代码片段 " + name;
  return typeof port === "number"
    ? user + "@" + name + ":" + port
    : "关键词 " + name;
}
const review = computed(() => {
  const conflicts: { id: string; left: string; right: string }[] = [];
  const p = preview.value;
  if (!p || !props.reconcile || service.value !== "webdav") return;
  const local = decode(source.value);
  const remote = p;
  const prior: Snapshot = previous.value
    ? decode(previous.value)
    : { version: 1, hosts: [], rules: [] };
  const next = combine(
    selectRange(prior, range.value),
    local,
    selectRange(remote, range.value),
    true,
    (id, l, r) => {
      conflicts.push({
        id,
        left: describe(l),
        right: describe(r),
      });
      return choices.value[id] === "remote" ? "remote" : "local";
    },
  );
  const keys = (d: Snapshot) => [
    ...(d.macros ?? []).map((m) => ({
      key: JSON.stringify([m.name, "macro"]),
      name: "宏 " + m.name,
    })),
    ...(d.snippets ?? []).map((c) => ({
      key: JSON.stringify([c.command, "snippet"]),
      name: "代码片段 " + c.command,
    })),
    ...d.hosts.map((h) => ({
      key: JSON.stringify([h.host, h.port, h.user]),
      name: h.name,
    })),
    ...d.rules.map((r) => ({
      key: JSON.stringify([r.text, r.caseSensitive, r.regex]),
      name: r.text,
    })),
  ];
  const keep = new Set(keys(next).map((k) => k.key));
  const removed = (d: Snapshot) =>
    keys(d)
      .filter((k) => !keep.has(k.key))
      .map((k) => k.name);
  const here = removed(local),
    there = removed(selectRange(remote, range.value));
  return {
    next: selectRange(next, range.value, remote),
    conflicts,
    here,
    there,
    blocked:
      conflicts.some((c) => !choices.value[c.id]) ||
      (!deletes.value && !!(here.length || there.length)),
  };
});
const oneClick = ref(false);
let disposed = false;
onBeforeUnmount(() => {
  disposed = true;
});
const partial = computed(() => !range.value.hosts || !range.value.rules);
function credentials() {
  return {
    url: url.value,
    user: user.value,
    token: token.value,
    etag: etag.value,
  };
}
async function finishRound() {
  if (disposed) return;
  let detail = "";
  if (includePasswords.value && props.passwords) {
    const decisions: Decisions = {};
    for (const c of passwordConflicts.value)
      decisions[c.id] = { side: sides.value[c.id], version: c.version };
    const result = await syncPasswords(
      credentials(),
      props.passwords,
      decisions,
    ).catch((e) => {
      throw Error("地址簿已同步，密码同步失败 · " + String(e));
    });
    passwordConflicts.value = result.conflicts;
    sides.value = {};
    if (result.conflicts.length) {
      msg.value = result.message;
      return;
    }
    detail = " · " + result.message;
  }
  if (disposed) return;
  if (range.value.keys) {
    detail += " · " + (await syncKeys(credentials()));
    if (disposed) return;
  }
  completed(url.value, user.value);
  msg.value = "同步完成" + detail;
  if (metadata(range.value) && !etag.value.startsWith('"'))
    msg.value += "。服务未提供强 ETag，后续覆盖可能受限。";
  if (!disposed && policy.value === "change") autoUpload(detail);
}
async function sync(push: boolean, single = false, merged?: Snapshot) {
  if (busy.value) return;
  if (!metadata(range.value) && !(single && range.value.keys)) {
    msg.value = "请至少选择一个同步范围";
    return;
  }
  if (
    single &&
    (includePasswords.value || range.value.keys) &&
    !/^https:\/\//i.test(url.value)
  ) {
    msg.value = "同步 SSH 密码或密钥需要 HTTPS";
    return;
  }
  if (single && passwordConflicts.value.some((c) => !sides.value[c.id])) {
    msg.value = "请选择要保留的密码版本";
    return;
  }
  if (push && !single && partial.value) {
    msg.value = "部分范围请使用同步，保留未勾选的远端内容";
    return;
  }
  oneClick.value = single;
  if (
    !url.value ||
    (service.value === "webdav" && !user.value) ||
    !token.value ||
    (service.value !== "webdav" &&
      (Array.from(secret.value).length < 6 || secret.value === token.value))
  ) {
    msg.value =
      service.value === "webdav"
        ? "请填写地址、用户名和应用密码"
        : "请填写完整，并使用至少 6 位的独立同步口令";
    return;
  }
  if (push && !single && !confirm.value) {
    confirm.value = true;
    msg.value = "将所选本机数据写入云端，确认后继续";
    return;
  }
  busy.value = true;
  msg.value = "";
  confirm.value = false;
  try {
    syncStatus.value = "";
    const start = snapshot();
    if (single && !metadata(range.value)) {
      localStorage.webdavUrl = url.value;
      localStorage.webdavUser = user.value;
      baseline.value = start;
      await finishRound();
      return;
    }
    const local = decode(start);
    const payload = merged
      ? JSON.stringify(merged)
      : push && !single && baseline.value
        ? JSON.stringify(
            selectRange(local, range.value, decode(baseline.value)),
          )
        : start;
    const result = await invoke<{ data: string | null; etag: string }>(
      "cloud_sync",
      {
        service: service.value,
        url: url.value,
        user: user.value,
        token: token.value,
        secret: secret.value,
        etag: etag.value,
        upload: push ? payload : null,
      },
    ).catch((error) => {
      if (
        single &&
        !push &&
        service.value === "webdav" &&
        String(error).startsWith("WebDAV 404：")
      ) {
        return { data: null, etag: "" };
      }
      throw error;
    });
    // Closing settings also blocks the password stage of a late metadata write.
    if (disposed) return;
    if (!push && payload !== snapshot())
      throw Error("下载期间本机内容已变更，请重新同步");
    if (service.value === "webdav") {
      localStorage.webdavUrl = url.value;
      localStorage.webdavUser = user.value;
    }
    if (single && !push && result.data === null) {
      etag.value = "";
      busy.value = false;
      return await sync(true, true);
    }
    if (push) {
      if (service.value === "webdav") checkpoint().save(payload);
      baseline.value = payload;
      etag.value = result.etag;
      msg.value =
        service.value === "webdav" && !result.etag.startsWith('"')
          ? "已上传。服务未提供强 ETag，无法安全自动覆盖。"
          : "已上传加密快照";
      if (single && start !== snapshot())
        throw Error("上传期间本机已变更，请重新同步");
      if (single) await finishRound();
      return;
    }
    const data = decode(result.data || "");
    deletes.value = false;
    choices.value = {};
    source.value = snapshot();
    previous.value = service.value === "webdav" ? checkpoint().load() : "";
    if (props.reconcile && service.value === "webdav") {
      combine(
        selectRange(
          previous.value
            ? decode(previous.value)
            : { version: 1, hosts: [], rules: [] },
          range.value,
        ),
        decode(source.value),
        selectRange(data, range.value),
        true,
        () => "local",
      );
    }
    if (data.version !== 1 || !Array.isArray(data.hosts))
      throw Error("云端地址簿格式不正确");
    previewTag.value = result.etag;
    preview.value = data;
    if (single && review.value && !review.value.blocked) {
      busy.value = false;
      await finishSync();
    }
  } catch (e) {
    msg.value = String(e);
  } finally {
    busy.value = false;
  }
}
function autoUpload(detail: string) {
  const addresses = props.addresses,
    apply = props.reconcile,
    selected = range.value;
  if (!apply) return;
  const passwords = includePasswords.value ? props.passwords : undefined;
  startSync(credentials(), () => snapshot(selected, addresses), {
    checkpoint: checkpoint().save,
    base: baseline.value,
    remove: autoDelete.value,
    range: selected,
    passwords,
    onChange: true,
    apply(data) {
      if (selected.hosts) apply(data.hosts);
      if (selected.rules) applyRules(data.rules);
      applyPreferences(data, selected);
    },
  });
  syncStatus.value =
    "已启用变动同步" + (autoDelete.value ? "（含删除）" : "") + detail;
  token.value = secret.value = "";
}
async function finishSync() {
  const plan = review.value;
  const remote = preview.value;
  if (!plan || !remote || plan.blocked) return;
  const changed = JSON.stringify(plan.next) !== JSON.stringify(remote);
  merge();
  if (preview.value) return;
  if (!changed) {
    busy.value = true;
    try {
      await finishRound();
    } catch (e) {
      msg.value = String(e);
    } finally {
      busy.value = false;
    }
  } else if (!/^"[^"]+"$/.test(previewTag.value)) {
    msg.value =
      "已合并到本机。服务器缺少强 ETag，为避免覆盖其他设备的修改，未写入云端。";
  } else {
    await sync(true, true, plan.next);
  }
}
function merge() {
  const p = preview.value;
  if (!p) return;
  try {
    const plan = review.value;
    if (plan?.blocked) return;
    if (source.value !== snapshot())
      throw Error("本机内容已变更，请取消并重新下载预览");
    const next = plan
      ? plan.next.rules
      : validateRules([
          ...rules.value,
          ...p.rules.filter(
            (r) =>
              !rules.value.some(
                (x) =>
                  x.text === r.text &&
                  x.regex === r.regex &&
                  x.caseSensitive === r.caseSensitive,
              ),
          ),
        ]);
    baseline.value = JSON.stringify(p);
    if (range.value.hosts) {
      if (plan) props.reconcile!(plan.next.hosts);
      else props.merge(p.hosts);
    }
    if (range.value.rules) applyRules(next);
    if (plan) applyPreferences(plan.next, range.value);
    if (service.value === "webdav") checkpoint().save(baseline.value);
    deletes.value = false;
    etag.value = previewTag.value;
    preview.value = undefined;
    msg.value = "已合并到本机。点击同步以更新云端。";
  } catch (e) {
    msg.value = String(e);
  }
}
</script>
<template>
  <fieldset class="cloud" :disabled="busy">
    <div v-if="service === 'webdav'" class="sync-policy">
      <span>同步策略</span>
      <select v-model="policy" aria-label="同步策略" :disabled="syncing">
        <option value="manual">手动</option>
        <option value="change">数据变动时</option>
      </select>
    </div>
    <div v-if="service === 'webdav'" class="sync-scope">
      <span>范围</span>
      <label
        ><input
          type="checkbox"
          :disabled="automatic"
          v-model="hostScope"
        />我的主机</label
      >
      <label
        ><input
          type="checkbox"
          :disabled="automatic"
          v-model="extra.keys"
        />我的密钥</label
      >
      <label
        ><input
          type="checkbox"
          :disabled="automatic"
          v-model="ruleScope"
        />关键词高亮</label
      >
      <label
        ><input
          type="checkbox"
          :disabled="automatic"
          v-model="extra.macros"
        />宏</label
      >
      <label
        ><input
          type="checkbox"
          :disabled="automatic"
          v-model="extra.keyboard"
        />键盘</label
      >
      <label
        ><input
          type="checkbox"
          :disabled="automatic"
          v-model="extra.snippets"
        />代码片段</label
      >
      <label v-if="passwords && hostScope" class="sync-password"
        ><input
          type="checkbox"
          :disabled="automatic"
          v-model="passwordScope"
        />包含 SSH 密码</label
      >
    </div>
    <small v-if="automatic">{{ user }} · {{ url }}</small>
    <div v-if="automatic || syncStatus" class="sync-status">
      <small>{{ syncStatus }}</small><button
        v-if="automatic"
        type="button"
        @click="policy = 'manual'"
        :disabled="syncing"
      >
        停止自动同步
      </button>
    </div>
    <div v-if="automatic" class="tools-row sync-actions">
      <button type="button" :disabled="syncing" @click="syncNow()">
        <RefreshCw />{{ syncing ? "同步中…" : "同步" }}</button
      ><slot />
    </div>
    <template v-else>
      <select v-model="service" aria-label="同步服务">
        <option value="webdav">WebDAV</option>
        <option value="github">GitHub Gist</option>
        <option value="gitlab">GitLab Snippet</option>
        <option value="gitee">Gitee 代码片段</option></select
      ><small v-if="service !== 'webdav'"
        >填写已有非公开片段的 ID。只更新 termnest.enc
        文件。不要同时在多个设备写入。</small
      >
      <small
        v-if="service === 'webdav' && /^http:/i.test(url)"
        role="alert"
        style="color: var(--text)"
        >HTTP 会明文传输用户名和应用密码。截获者也能解密默认快照，建议使用
        HTTPS。</small
      >
      <input
        v-model.trim="url"
        :placeholder="
          service === 'webdav' ? 'https://dav.example.org/dav/' : '私密片段 ID'
        "
      />
      <div class="tools-row">
        <input
          v-if="service === 'webdav'"
          v-model.trim="user"
          autocomplete="off"
          placeholder="用户名"
        /><input
          v-model="token"
          autocomplete="off"
          type="password"
          :placeholder="service === 'webdav' ? '应用密码' : '访问令牌'"
        />
      </div>
      <input
        v-if="service !== 'webdav'"
        v-model="secret"
        type="password"
        autocomplete="off"
        placeholder="独立的同步口令，至少 6 位"
      />
      <small v-if="range.keys"
        >仅同步本应用生成的加密私钥，不上传私钥口令。</small
      >
      <template v-if="includePasswords">
        <small>应用密码可解密 SSH 密码，请使用可信的 HTTPS 服务。</small>
        <label v-for="c in passwordConflicts" :key="c.id" class="resolution">
          密码冲突 · {{ c.label }}
          <select v-model="sides[c.id]">
            <option disabled :value="undefined">请选择保留版本</option>
            <option value="local">保留本机，更新云端</option>
            <option value="remote">保留云端，更新本机</option>
          </select>
        </label>
      </template>
      <small v-if="service === 'webdav' && policy === 'change'"
        >点「同步」后本次运行生效。变动后等待 2.5 秒再同步。</small
      >
      <div class="tools-row sync-actions">
        <button
          v-if="service === 'webdav'"
          type="button"
          :disabled="!!preview"
          @click="sync(false, true)"
        >
          <RefreshCw />同步
        </button>
        <slot />
      </div>

      <details :open="service !== 'webdav'">
        <summary>高级选项</summary>
        <label
          class="choice"
          v-if="service === 'webdav' && policy === 'change'"
        >
          <input
            type="checkbox"
            v-model="autoDelete"
          />本次运行自动同步主机、规则、宏和代码片段的删除
        </label>
        <small v-if="service === 'webdav'"
          >预览与上传快照不含密钥和密码。宏与代码片段可能含敏感输入，请先检查。目录以
          / 结尾时使用 NestTerm.bin。请勿与 Termora 共用文件。</small
        >
        <div class="tools-row">
          <button type="button" @click="sync(false)">
            <CloudDownload />下载预览</button
          ><button
            type="button"
            :disabled="!!preview || partial"
            @click="sync(true)"
          >
            <CloudUpload />{{ confirm ? "确认写入" : "上传快照" }}
          </button>
        </div>
      </details>
      <div v-if="preview">
        {{ preview.hosts.length }} 台主机 · {{ preview.rules.length }} 条规则
        <template v-if="preview.macros">
          · {{ preview.macros.length }} 个宏</template
        >
        <template v-if="preview.snippets">
          · {{ preview.snippets.length }} 条代码片段</template
        >
        <template v-if="preview.keyboard"> · 键盘</template>
        <template v-if="review">
          <small
            >{{ previous ? "与本设备上次同步版本对账" : "首次合并" }} · 合并后
            {{ review.next.hosts.length }} 台主机 /
            {{ review.next.rules.length }} 条规则</small
          >
          <label
            v-for="c in review.conflicts"
            :key="c.id"
            style="overflow-wrap: anywhere"
            class="resolution"
            >冲突 · {{ title(c.id) }} <small>本机 {{ c.left }}</small
            ><small>云端 {{ c.right }}</small>
            <select v-model="choices[c.id]">
              <option disabled :value="undefined">请选择保留版本</option>
              <option value="local">采用本机</option>
              <option value="remote">采用云端</option>
            </select>
          </label>
          <small v-if="review.here.length"
            >本机将删除 {{ review.here.join("、") }}</small
          >
          <small v-if="review.there.length"
            >上传后云端将删除 {{ review.there.join("、") }}</small
          >
          <label v-if="review.here.length || review.there.length" class="choice"
            ><input type="checkbox" v-model="deletes" />允许上述删除</label
          >
        </template>
        <button
          type="button"
          :disabled="review?.blocked"
          @click="oneClick ? finishSync() : merge()"
        >
          {{ oneClick ? "确认同步" : "合并到本机" }}</button><button
          type="button"
          @click="preview = undefined"
        >
          取消
        </button>
      </div>
      <small>{{
        busy
          ? "正在同步…"
          : msg ||
            "导入支持 NestTerm JSON、Termora JSON 和 CSV。导出只含地址簿。"
      }}</small>
    </template>
    <small
      v-if="
        lastSync &&
        service === 'webdav' &&
        lastAccount === JSON.stringify([url, user])
      "
      >上次同步时间：{{ lastSync }}</small
    >
  </fieldset>
</template>
<style scoped>
.cloud {
  overflow-wrap: anywhere;
  gap: 7px;
  grid-template-columns: minmax(0, 1fr);
}
.sync-status {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}
.sync-policy {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px 14px;
}
.sync-policy span,
.sync-scope span {
  width: 58px;
  color: var(--ink);
}
.sync-policy select {
  width: 154px;
}
.sync-scope {
  display: grid;
  grid-template-columns: 58px max-content max-content max-content;
  gap: 8px 14px;
  align-items: center;
}
.sync-scope span {
  grid-row: 1/3;
  align-self: start;
}
.sync-scope .sync-password {
  grid-column: 2/-1;
  color: var(--muted);
}
@media (max-width: 710px) {
  .sync-scope {
    grid-template-columns: 48px max-content max-content;
    gap: 6px 9px;
  }
  .sync-scope span {
    grid-row: 1/4;
  }
}
.sync-scope label {
  display: inline-flex;
  gap: 5px;
  align-items: center;
  white-space: nowrap;
}
.sync-scope input {
  margin: 0;
}
</style>
