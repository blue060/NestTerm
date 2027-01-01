<script setup lang="ts">
import { automatic, startSync, stopSync, syncStatus } from "./sync";
import { decode, combine, type Snapshot } from "./mirror";
import { computed, onBeforeUnmount, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { CloudDownload, CloudUpload, RefreshCw } from "lucide-vue-next";
import { rules, validateRules, applyRules, type Rule } from "./rules";
const props = defineProps<{
  addresses: () => unknown[];
  merge: (items: unknown[]) => void;
  reconcile?: (items: import("./mirror").Address[]) => void;
}>();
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
const preview = ref<{ hosts: unknown[]; rules: Rule[]; etag: string }>();
watch(service, () => {
  url.value = service.value === "webdav" ? localStorage.webdavUrl || "" : "";
  user.value = service.value === "webdav" ? localStorage.webdavUser || "" : "";
  token.value = "";
  secret.value = "";
  etag.value = "";
  preview.value = undefined;
});
watch([url, user, secret, token], () => {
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
function snapshot() {
  return JSON.stringify({
    version: 1,
    hosts: props.addresses(),
    rules: rules.value,
  });
}
function checkpoint() {
  const key =
    "mirror:" + JSON.stringify([service.value, url.value, user.value]);
  return {
    load: () => localStorage.getItem(key) || "",
    save: (raw: string) =>
      localStorage.setItem(key, JSON.stringify(decode(raw))),
  };
}
function describe(item: unknown) {
  if (!item) return "已删除";
  if (Array.isArray(item))
    return item.map((id) => JSON.parse(id)[0]).join(" → ");
  const row = item as Rule & import("./mirror").Address;
  if (row.host) return row.name + " · " + (row.group || "未分组");
  return [row.text, row.group, row.enabled ? "启用" : "停用", row.fg, row.bg]
    .filter(Boolean)
    .join(" · ");
}
function title(id: string) {
  if (id.startsWith("排序 ")) return "列表顺序";
  const [name, port, user] = JSON.parse(id);
  return typeof port === "number"
    ? user + "@" + name + ":" + port
    : "关键词 " + name;
}
const review = computed(() => {
  const conflicts: { id: string; left: string; right: string }[] = [];
  const p = preview.value;
  if (!p || !props.reconcile || service.value !== "webdav") return;
  const local = decode(source.value);
  const remote = decode(
    JSON.stringify({ version: 1, hosts: p.hosts, rules: p.rules }),
  );
  const prior: Snapshot = previous.value
    ? decode(previous.value)
    : { version: 1, hosts: [], rules: [] };
  const next = combine(prior, local, remote, true, (id, l, r) => {
    conflicts.push({
      id,
      left: describe(l),
      right: describe(r),
    });
    return choices.value[id] === "remote" ? "remote" : "local";
  });
  const keys = (d: Snapshot) => [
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
    there = removed(remote);
  return {
    next,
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
onBeforeUnmount(() => { disposed = true; });
const lastSync = ref(localStorage.lastWebdavSync || "");
function completed() {
  lastSync.value = new Date().toLocaleString();
  localStorage.lastWebdavSync = lastSync.value;
}
async function sync(push: boolean, single = false) {
  if (busy.value) return;
  oneClick.value = single;
  if (
    !url.value ||
    (service.value === "webdav" && !user.value) ||
    !token.value ||
    (service.value!=="webdav" &&
     (Array.from(secret.value).length < 6 || secret.value === token.value))
  ) {
    msg.value = service.value==="webdav" ? "请填写地址、用户名和应用密码" : "请填写完整，并使用至少 6 位的独立同步口令";
    return;
  }
  if (push && !single && !confirm.value) {
    confirm.value = true;
    msg.value = "将用本机地址簿和规则写入云端，确认后继续";
    return;
  }
  busy.value = true;
  msg.value = "";
  confirm.value = false;
  try {
    const payload = snapshot();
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
    ).catch(error => {
      if (single && !push && service.value === "webdav" && String(error).startsWith("WebDAV 404：")) {
        return { data: null, etag: "" };
      }
      throw error;
    });
    // A closed preview must never apply a late download or start a new PUT.
    if (!push && disposed) return;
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
      if (single) completed();
      if (service.value === "webdav") checkpoint().save(payload);
      baseline.value = payload;
      etag.value = result.etag;
      msg.value = service.value === "webdav" && !result.etag.startsWith('"')
        ? "已上传。服务未提供强 ETag，无法安全自动覆盖。"
        : single ? "同步完成" : "已上传加密快照";
      return;
    }
    const data = decode(result.data || "");
    deletes.value = false;
    choices.value = {};
    source.value = snapshot();
    previous.value = service.value === "webdav" ? checkpoint().load() : "";
    if (props.reconcile && service.value === "webdav") {
      combine(
        previous.value
          ? decode(previous.value)
          : { version: 1, hosts: [], rules: [] },
        decode(source.value),
        data,
        true,
        () => "local",
      );
    }
    if (data.version !== 1 || !Array.isArray(data.hosts))
      throw Error("云端地址簿格式不正确");
    preview.value = {
      hosts: data.hosts,
      rules: validateRules(data.rules),
      etag: result.etag,
    };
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
function autoUpload() {
  const addresses = props.addresses,
    apply = props.reconcile;
  if (!apply) return;
  startSync(
    {
      url: url.value,
      user: user.value,
      token: token.value,
      secret: secret.value,
      etag: etag.value,
    },
    () =>
      JSON.stringify({ version: 1, hosts: addresses(), rules: rules.value }),
    {
      checkpoint: checkpoint().save,
      base: baseline.value,
      remove: deletes.value,
      apply(data) {
        apply(data.hosts);
        applyRules(data.rules);
      },
    },
  );
  token.value = secret.value = "";
}
async function finishSync() {
  const plan = review.value;
  const remote = preview.value;
  if (!plan || !remote || plan.blocked) return;
  const changed = JSON.stringify(plan.next) !== JSON.stringify({ version: 1, hosts: remote.hosts, rules: remote.rules });
  merge();
  if (preview.value) return;
  if (!changed) {
    completed();
    msg.value = "同步完成";
  } else if (!/^"[^"]+"$/.test(remote.etag)) {
    msg.value = "已合并到本机。服务器缺少强 ETag，为避免覆盖其他设备的修改，未写入云端。";
  } else {
    await sync(true, true);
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
    baseline.value = JSON.stringify({
      version: 1,
      hosts: p.hosts,
      rules: p.rules,
    });
    if (plan) props.reconcile!(plan.next.hosts);
    else props.merge(p.hosts);
    applyRules(next);
    if (service.value === "webdav") checkpoint().save(baseline.value);
    deletes.value = false;
    etag.value = p.etag;
    preview.value = undefined;
    msg.value = "已合并到本机。上传快照或开启双向同步以更新云端。";
  } catch (e) {
    msg.value = String(e);
  }
}
</script>
<template>
  <fieldset class="cloud" :disabled="busy">
    <b>同步设置</b>
    <div v-if="automatic || syncStatus">
      <small>{{ syncStatus }}</small><button
        v-if="automatic"
        type="button"
        @click="stopSync()"
      >
        停止并清除口令
      </button>
    </div>
    <div v-if="automatic" class="tools-row sync-actions"><slot /></div>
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
        >HTTP 会明文传输用户名和应用密码。截获者也能解密默认快照，建议使用 HTTPS。</small
      >
      <input
        v-model.trim="url"
        :placeholder="
          service === 'webdav'
            ? 'https://dav.example.org/dav/'
            : '私密片段 ID'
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
      <input v-if="service !== 'webdav'"
        v-model="secret"
        type="password"
        autocomplete="off"
        placeholder="独立的同步口令，至少 6 位"
      />
      <div class="tools-row sync-actions">
        <button v-if="service === 'webdav'" type="button" :disabled="!!preview" @click="sync(false,true)">
          <RefreshCw />同步
        </button>
        <slot />
      </div>
      <small v-if="lastSync && service === 'webdav'">上次同步时间：{{ lastSync }}</small>
      <details :open="service !== 'webdav'">
        <summary>高级选项</summary>
        <small>同步主机地址簿和高亮规则，不含密码。目录以 / 结尾时使用 NestTerm.bin。请勿与 Termora 共用文件。</small>
        <div class="tools-row">
        <button type="button" @click="sync(false)">
          <CloudDownload />下载预览</button
        ><button type="button" :disabled="!!preview" @click="sync(true)">
          <CloudUpload />{{ confirm ? "确认写入" : "上传快照" }}
        </button>
        </div>
      </details>
      <div v-if="preview">
        {{ preview.hosts.length }} 台主机 · {{ preview.rules.length }} 条规则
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
        <button type="button" :disabled="review?.blocked" @click="oneClick ? finishSync() : merge()">
          {{ oneClick ? "确认同步" : "合并到本机" }}</button
        ><button type="button" @click="preview = undefined">取消</button>
      </div>
      <small>{{
        busy
          ? "正在同步…"
          : msg ||
            "同步主机和高亮规则。导入支持 NestTerm JSON、Termora JSON 和 CSV。"
      }}</small>
      <details
        v-if="service === 'webdav' && etag.startsWith('&quot;') && !preview"
        ><summary>自动同步</summary><small
          >每分钟拉取，本地变更后先检查再写入。仅本次运行保留口令。冲突、缺少版本或受保护主机删除会暂停。</small
        ><label class="choice"
          ><input
            type="checkbox"
            v-model="deletes"
          />允许双向删除本次基线中的地址与规则</label
        ><button type="button" @click="autoUpload">
          本次运行开启双向同步
        </button></details
      >
    </template>
  </fieldset>
</template>
