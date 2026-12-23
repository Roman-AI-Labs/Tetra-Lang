import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// Tauri expects a fixed dev port and a relative base so the bundled frontend
// can be loaded from the app's custom protocol.
export default defineConfig({
  plugins: [react()],
  // Prevent Vite from obscuring Rust errors.
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: {
      // Do not watch the Rust sources; tauri-cli handles those.
      ignored: ["**/src-tauri/**"],
    },
  },
  // Produce a relative-path build so the Tauri shell can serve it.
  base: "./",
  build: {
    target: "es2021",
    outDir: "dist",
    emptyOutDir: true,
  },
});
