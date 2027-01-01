import { setTheme } from "@tauri-apps/api/app";
import { look, options } from "./appearance";
import { createApp, watch } from "vue";
import App from "./App.vue";
import "@fontsource/jetbrains-mono/latin-400.css";
import "@fontsource/jetbrains-mono/latin-700.css";
import "./style.css";
if ("__TAURI_INTERNALS__" in window)
  watch(
    () =>
      look.mode === "system"
        ? null
        : parseInt(options.value.theme.background!.slice(1, 3), 16) > 170
          ? ("light" as const)
          : ("dark" as const),
    (scheme) => void setTheme(scheme).catch(console.warn),
    { immediate: true },
  );
// Complete the font measurement before xterm initializes its cell grid.
Promise.allSettled(
  [400, 700].map(weight => document.fonts.load(`${weight} 14px "JetBrains Mono"`, "W")),
)
  .finally(() => createApp(App).mount("#app"));

// Keep drops outside the SFTP destination from navigating the webview.
window.addEventListener("dragover", (e) => e.preventDefault());
window.addEventListener("drop", (e) => e.preventDefault());
