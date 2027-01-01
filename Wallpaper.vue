<script setup lang="ts">
import { invoke, isTauri } from "@tauri-apps/api/core";
async function browse() {
  if (!isTauri() || !navigator.platform.includes("Mac")) {
    picker.value?.click();
    return;
  }
  wallError.value = "";
  try {
    const bytes = await invoke<ArrayBuffer>("pick_wallpaper");
    if (bytes.byteLength) {
      const movie =
        String.fromCharCode(...new Uint8Array(bytes).slice(4, 8)) === "ftyp";
      await chooseImage(
        new File([bytes], movie ? "wall.mp4" : "wall.jpg", {
          type: movie ? "video/mp4" : "image/jpeg",
        }),
      );
    }
  } catch (e) {
    wallError.value = String(e);
  }
}
import { ref } from "vue";
import { ChevronDown } from "lucide-vue-next";
import { look, terminalWallpaper } from "./appearance";
import { chooseImage, motion, wallpaper, wallError, saving } from "./wallpaper";
const presets = {
  none: "纯色",
  ocean: "潮汐",
  cottage: "乡村小屋",
  london: "伦敦", apricot: "杏花", fuji: "富士山",
};
const titles:Record<string,string>={...presets,image:"本机图片"};
const picker = ref<HTMLInputElement>();
function select() {
  const file = picker.value?.files?.[0];
  if (file) void chooseImage(file);
  if (picker.value) picker.value.value = "";
}
</script>
<template>
  <details class="wallbox">
    <summary>
      <span>工作区背景</span>
      <span class="wall-thumb" aria-hidden="true">
        <video v-if="motion && look.wall==='image'" :src="wallpaper+'#t=0.1'" muted playsinline preload="metadata"></video>
      </span>
      <small>{{
        look.wall === "image" && motion ? "动态壁纸" : titles[look.wall]
      }}</small><ChevronDown />
    </summary>
    <div class="wall-grid">
      <button
        v-for="(name, k) in presets"
        type="button"
        :class="k"
        :aria-pressed="look.wall === k"
        @click="look.wall = k"
      >
        {{ name }}
      </button>
      <button type="button" class="choose-wall" :disabled="saving" @click="browse">
        图片 / MP4
      </button>
      <input
        hidden
        ref="picker"
        type="file"
        accept="image/png,image/jpeg,image/webp,image/avif,image/gif,image/bmp,video/mp4"
        @change="select"
      />
    </div>
    <div v-if="wallpaper" class="tools-row">
      <button type="button" @click="look.wall = 'image'">使用本机背景</button
      ><button type="button" @click="chooseImage()">移除副本</button>
    </div>
    <template v-if="look.wall !== 'none'">
      <div class="wall-sample">
        <video
          v-if="motion && look.wall === 'image'"
          class="wall-video"
          :src="wallpaper"
          muted
          playsinline
          autoplay loop
        ></video>
      </div>
      <label
        >浓度 {{ look.opacity }}%
        <input type="range" min="5" max="100" v-model.number="look.opacity"
      /></label>
      <label
        >边缘羽化 {{ look.feather }}%
        <input type="range" min="0" max="50" v-model.number="look.feather"
      /></label>
      <label class="choice"
        ><input
          type="checkbox"
          v-model="look.wallSidebar"
        />延伸至主机侧栏</label
      >
      <label v-if="['cottage','london','apricot','fuji','image'].includes(look.wall)"
        >显示方式<select v-model="look.fit">
          <option value="cover">铺满</option>
          <option value="contain">完整显示</option>
        </select></label
      >
      <label class="choice"
        ><input
          type="checkbox"
          v-model="terminalWallpaper"
        />同时用于终端</label
      >
    </template>
    <small role="status">{{
      saving
        ? "正在处理图片…"
        : wallError ||
          "仅保存在本机。MP4 静音循环播放，建议 H.264，最大 128 MiB。"
    }}</small>
  </details>
</template>
