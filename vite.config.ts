import { defineConfig } from "vite";
import vue from "@vitejs/plugin-vue";
import tailwindcss from "@tailwindcss/vite";
import VueI18nPlugin from "@intlify/unplugin-vue-i18n/vite";
// @ts-expect-error type error without @types/node package
import process from "node:process";
import pkg from "./package.json" with { type: "json" };

const host = process.env.TAURI_DEV_HOST;

// https://vite.dev/config/
export default defineConfig(() => ({
  plugins: [
    vue(),
    tailwindcss(),
    // Precompiles src/locales/*.json and uses vue-i18n's runtime-only build: no message compiler
    // at runtime, so nothing needs `eval` under the app's CSP.
    VueI18nPlugin({
      include: [new URL("./src/locales/**", import.meta.url).pathname],
      fullInstall: false,
      dropMessageCompiler: true,
    }),
  ],
  // package.json is the one place the version lives (tauri.conf.json points at it too).
  define: { __APP_VERSION__: JSON.stringify(pkg.version) },
  // The open-source license list (src/generated/licenses.json, ~1 MB) is its own lazy chunk.
  build: { chunkSizeWarningLimit: 1200 },

  // Vite options tailored for Tauri development, only applied in `tauri dev` or `tauri build`:
  // 1. don't hide Rust errors
  clearScreen: false,
  // 2. Tauri expects a fixed port
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host ? { protocol: "ws", host, port: 1421 } : undefined,
    // 3. don't watch src-tauri
    watch: { ignored: ["**/src-tauri/**"] },
  },
}));
