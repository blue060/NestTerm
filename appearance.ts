import { reactive, watch, computed, ref, watchEffect } from "vue";
import type { ITheme } from "@xterm/xterm";

const colors: Record<string, string> = {
  Graphite: "121619 d4dcdc 324849 e98b80 8dcaa7 e2be81 84afdc c7a2db 70c7c1",
  Light: "ffffff 222731 c9e0ff b23830 167349 925d05 1767ce 873e91 087476",
  Dark: "17191e e6e9ef 35496a f27878 85c998 e7c27c 87b4ee c59cdb 67c5cc",
  Dracula: "282935 eaeaea 454961 ff646c 60ec86 f1ef98 bca5ff ff86ce 86def5",
  "iTerm2 Dark":
    "17191c d9d9d9 394763 f36568 55c478 d9bd63 639fe7 c783cb 61c5c6",
  "Termius Dark":
    "141729 21b568 2a4661 ff8c90 63d4ac f5c47d 70aef5 b9a4ff 69cfec",
  "Termius Light":
    "d5dde0 32364a c7def9 c23957 157754 925f10 275cbd 8054ae 147586",
  "Atom One Dark":
    "1e2127 abb2bf 414855 e06c75 98c379 e5c07b 61afef c678dd 56b6c2",
  "Atom One Light":
    "f9f9f9 383a42 d5e3f5 c93943 42772e 916008 236bb7 963fac 197887",
  "Everforest Dark":
    "282e32 d3c6aa 48554b e48380 a8c082 dbc083 82aeb5 d39bbb 84bd99",
  "Everforest Light":
    "fefbf1 5c6a72 e3e4bc b54042 536f16 94631a 326d86 a44473 1d7664",
  "Octocat Dark":
    "101216 d9d9d9 344d69 ff7870 81d492 f1c26c 70baff c49af1 79d4dd",
  "Octocat Light":
    "f4f4f4 3e3e3e cddfee b52436 267539 906419 155fad 753fad 12737b",
  "Night Owl": "011627 d6deeb 80a4c2 ef5350 22da6e c5e478 82aaff c792ea 21c7a8",
  "Light Owl": "fbfbfb 403f53 cce5ee c13552 39723a 986318 2768aa 8d4ba6 067977",
  "Nord Dark": "2e3440 d8dee9 475269 d77783 a3be8c ebcb8b 81a1c1 b48ead 88c0d0",
  "Nord Light":
    "e5e9f0 414858 cdd9e9 a6384c 4d6b37 865819 3c6294 874978 286c7e",
  "GitHub Dark":
    "101216 d9d9d9 254264 ff7b72 7ee787 e3b341 79c0ff d2a8ff 6cd9de",
  "GitHub Light":
    "f4f4f4 3e3e3e c8e1ff cf222e 116329 875900 0969da 8250df 047080",
  Novel: "dfdbc3 3b2322 e5d4af 983d31 51682c 805416 365b8c 864476 336e66",
  Aura: "21202e edecee 463763 ff7882 70f4b3 f3d694 82aafa a887fe 78e5de",
  Cobalt2: "132738 ffffff 335a74 ff7272 a0f398 ffc600 80c7ff f792dd 70f2ef",
  "Ayu Dark": "0f1419 e6e1cf 28374a f07178 aad94c ffba64 59c2ff d2a6ff 95e6cb",
  "Ayu Light": "fafafa 5c6773 d9eaf7 c94642 537410 996110 2274b9 9152bc 157776",
  Homebrew: "000000 00ff00 24572c ff736c 49f953 f0ec5a 75b8ff e891f2 67f8dd",
  Pro: "000000 f2f2f2 343e52 ff6868 59dc71 f7d969 679bff d886ef 54e4df",
  Chalk: "2b2d2e d2d8d9 514941 e77678 a8c886 e6c270 85b8dc c992be 85cec6",
};
export const names = Object.keys(colors);
export function palette(name: string): ITheme {
  const [background, foreground, selectionBackground, ...hues] = (
    Object.hasOwn(colors, name) ? colors[name] : colors.Graphite
  )
    .split(" ")
    .map((x) => "#" + x);
  const light = parseInt(background.slice(1, 3), 16) > 170;
  const theme: ITheme = {
    background,
    foreground,
    selectionBackground,
    cursor: foreground,
    cursorAccent: background,
    black: light ? "#24282a" : "#191c20",
    white: light ? "#797e84" : "#d6d8da",
    brightBlack: light ? "#656b70" : "#858d93",
    brightWhite: light ? "#91979e" : "#ffffff",
  };
  ["Red", "Green", "Yellow", "Blue", "Magenta", "Cyan"].forEach((n, i) => {
    Object.assign(theme, {
      [n.toLowerCase()]: hues[i],
      ["bright" + n]: hues[i].replace(/[a-f0-9]{2}/g, (h) =>
        Math.round(parseInt(h, 16) * 0.8 + (light ? 0 : 51))
          .toString(16)
          .padStart(2, "0"),
      ),
    });
  });
  // NightOwlLaf specifies its own bright palette and cursor.
  if (name === "Night Owl")
    Object.assign(theme, {
      cursor: "#80a4c2",
      black: "#072945",
      white: "#e1f1ff",
      brightBlack: "#575656",
      brightRed: "#ff7472",
      brightGreen: "#40fa8d",
      brightYellow: "#ffeb95",
      brightBlue: "#a0beff",
      brightMagenta: "#daa4ff",
      brightCyan: "#7fdbca",
    });
  return theme;
}
export const fonts = [
  "系统等宽",
  "SF Mono",
  "Menlo",
  "Consolas",
  "Cascadia Mono",
  "JetBrains Mono",
  "Fira Code",
  "Monaco",
  "DejaVu Sans Mono",
];
export const defaults = {
  wall:"none",wallSidebar:true,darkTerminalWallpaper:false,feather:0,wallTerminal:true,fit:"cover",opacity:26,interfaceSize:13,
  ui: "rounded",
  family: "",
  weight: /Win/.test(navigator.platform) ? 400 : 500,
  name: "Light",
  mode: "system",
  font: "JetBrains Mono",
  details: false,
  size: 14,
  height: 1,
};
export const look = reactive({
  ...defaults,
  ...JSON.parse(localStorage.appearance || "{}"),
} as typeof defaults);
const media = window.matchMedia?.("(prefers-color-scheme: dark)");
const dark = ref(media?.matches ?? false);
media?.addEventListener("change", (e) => (dark.value = e.matches));
if (
  !JSON.parse(localStorage.appearance || "{}").mode &&
  look.name !== "Graphite" &&
  look.name !== "Light"
)
  look.mode = "custom";
export const current = computed(() =>
  look.mode === "system"
    ? dark.value
      ? "Dark"
      : "Light"
    : look.mode === "light"
      ? "Light"
      : look.mode === "dark"
        ? "Dark"
        : look.name,
);
const neutralDark = computed(() => ["GitHub Dark", "Octocat Dark"].includes(current.value));
// Keep the workspace wallpaper independent from these solid terminal themes.
export const terminalWallpaper = computed({
  get: () => neutralDark.value ? look.darkTerminalWallpaper : look.wallTerminal,
  set: (enabled: boolean) => {
    if (neutralDark.value) look.darkTerminalWallpaper = enabled;
    else look.wallTerminal = enabled;
  },
});
export function choose(name: string) {
  look.name = name;
  look.mode = "custom";
}
export const options = computed(() => ({
  theme: palette(current.value),
  fontFamily:
    (fonts.includes(look.font) && look.font !== fonts[0]
      ? '"' + look.font + '",'
      : "") + '"SF Mono",Menlo,Consolas,"Microsoft YaHei UI",monospace',
  fontSize: look.size,
  lineHeight: look.height,
}));
watch(look, (v) => (localStorage.appearance = JSON.stringify(v)));

watchEffect(() => {
  const root = document.documentElement,
    t = options.value.theme;
  const light = parseInt(t.background!.slice(1, 3), 16) > 170;
  const accent =
    current.value === "Light"
      ? "#1266d5"
      : current.value === "Dark"
        ? "#76b1ff"
        : t.blue!;
  root.dataset.theme = current.value;
  root.dataset.scheme = light ? "light" : "dark";
  root.style.colorScheme = root.dataset.scheme;
  for (const [key, value] of Object.entries({
    base: t.background!,
    text: neutralDark.value ? "#e6edf3" : t.foreground!,
    accent,
    focus: accent,
    mint: t.green!,
    danger: t.red!,
    button: light ? accent : "color-mix(in srgb, " + accent + " 55%, black)",
    gold: light ? "#ab6506" : "#f2bb69",
  }))
    root.style.setProperty("--" + key, value);
});

watchEffect(() => {
  const root = document.documentElement;
  root.dataset.typeface = look.ui;
  root.dataset.windows = String(/Win/.test(navigator.platform));
  if (look.ui === "custom" && look.family)
    root.style.setProperty(
      "--ui-font",
      '"' + CSS.escape(look.family) + '",system-ui,sans-serif',
    );
  else root.style.removeProperty("--ui-font");
  root.style.setProperty("--ui-weight", String(look.weight));
});
