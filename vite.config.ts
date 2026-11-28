import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// PandaNet frontend on the Clash Verge Rev backend
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: {
      ignored: ["**/src-tauri/**"],
    },
  },
  build: {
    target: "chrome110",
    outDir: "dist",
    emptyOutDir: true,
  },
});
