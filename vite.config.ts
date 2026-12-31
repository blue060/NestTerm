import vue from "@vitejs/plugin-vue";
export default { test: { include: ["tests/**/*.test.ts"] }, plugins: [vue()], server: { strictPort: true } };
