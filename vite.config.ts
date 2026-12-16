import { defineConfig } from "vite";

const DEV_PORT = 1420;
const HMR_PORT = 1421;

export default defineConfig({
  clearScreen: false,
  server: {
    port: DEV_PORT,
    strictPort: true,
    host: "127.0.0.1",
    hmr: {
      protocol: "ws",
      host: "127.0.0.1",
      port: HMR_PORT,
    },
    watch: {
      ignored: ["**/src-tauri/**"],
    },
  },
  build: {
    target: "es2023",
    sourcemap: false,
  },
});
