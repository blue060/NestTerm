import { ref, watchEffect } from "vue";
import { openDB } from "idb";
import { look, terminalWallpaper } from "./appearance";
if (look.wall === "mist") look.wall="cottage";
export const motion = ref(false);
export const wallpaper = ref(""),
  wallError = ref(""),
  saving = ref(false);
const db = () =>
  openDB("termnest-wallpaper", 1, {
    upgrade(d) {
      d.createObjectStore("background");
    },
  });
async function show(file?: Blob) {
  motion.value = file?.type === "video/mp4";
  const prior = wallpaper.value;
  wallpaper.value = file ? URL.createObjectURL(file) : "";
  if (prior) URL.revokeObjectURL(prior);
}
if (typeof indexedDB !== "undefined")
  void db()
    .then(async (store) => {
      const image = await store.get("background", "image");
      store.close();
      if (image && !saving.value && !wallpaper.value)
        await show(new Blob([image.bytes], { type: image.mime }));
    })
    .catch(() => (wallError.value = "本地图片不可用"));
export async function chooseImage(file?: File) {
  if (saving.value) return;
  saving.value = true;
  wallError.value = "";
  try {
    if (file?.type === "video/mp4") {
      if (file.size > 128 * 1024 * 1024) throw Error("动态壁纸上限 128 MiB");
      const video = document.createElement("video");
      video.muted = true;
      video.playsInline = true;
      const url = URL.createObjectURL(file);
      try {
        await new Promise<void>((ok, fail) => {
          const timeout = setTimeout(() => fail(Error("视频解码超时")), 15000);
          video.onloadeddata = () => {
            clearTimeout(timeout);
            video.videoWidth ? ok() : fail(Error("缺少视频画面"));
          };
          video.onerror = () => {
            clearTimeout(timeout);
            fail(Error("无法播放，请选择支持的 H.264 MP4"));
          };
          video.src = url;
          video.load();
        });
      } finally {
        video.removeAttribute("src");
        video.load();
        URL.revokeObjectURL(url);
      }
    } else if (file) {
      if (
        !/^image\/(png|jpeg|webp|avif|gif|bmp)$/.test(file.type) ||
        file.size > 64 * 1024 * 1024
      )
        throw Error("请选择 64 MiB 以内的静态图片");
      const image = new Image();
      image.src = URL.createObjectURL(file);
      try {
        await image.decode().catch(() => {
          throw Error("图片无法解码，请尝试 JPEG 或 PNG");
        });
        const scale = Math.min(
          1,
          3840 / Math.max(image.naturalWidth, image.naturalHeight),
        );
        if (scale < 1 || file.type === "image/gif") {
          const c = document.createElement("canvas");
          c.width = Math.max(1, Math.round(image.naturalWidth * scale));
          c.height = Math.max(1, Math.round(image.naturalHeight * scale));
          c.getContext("2d")!.drawImage(image, 0, 0, c.width, c.height);
          const blob = await new Promise<Blob>((ok, fail) =>
            c.toBlob(
              (b) => (b ? ok(b) : fail(Error("图片缩放失败"))),
              "image/png",
            ),
          );
          file = new File([blob], "wall.png", { type: blob.type });
        }
      } finally {
        URL.revokeObjectURL(image.src);
      }
    }
    const store = await db();
    try {
      if (file)
        await store.put(
          "background",
          { bytes: await file.arrayBuffer(), mime: file.type },
          "image",
        );
      else await store.delete("background", "image");
    } finally {
      store.close();
    }
    await show(file);
    look.wall = file ? "image" : "none";
  } catch (e) {
    wallError.value = String(e);
  } finally {
    saving.value = false;
  }
}
watchEffect(() => {
  const root = document.documentElement;
  root.dataset.wall = look.wall;
  root.dataset.wallSidebar = String(look.wallSidebar);
  root.style.setProperty(
    "--feather",
    Math.min(50, Math.max(0, look.feather)) + "%",
  );
  root.dataset.wallTerminal = String(terminalWallpaper.value);
  root.style.setProperty(
    "--wall-url",
    wallpaper.value && !motion.value
      ? 'url("' + wallpaper.value + '")'
      : "none",
  );
  root.style.setProperty("--wall-alpha", String(look.opacity / 100));
  root.style.setProperty(
    "--wall-fit",
    look.fit === "contain" ? "contain" : "cover",
  );
  root.style.setProperty("--interface-size", look.interfaceSize + "px");
});
