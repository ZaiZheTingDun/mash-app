import { fileURLToPath } from "node:url";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [react()],
  resolve: {
    // All Mash components import the same relative src/tauri module.
    alias: [{
      find: /^(?:\.\.\/)+tauri(?:\.ts)?$/,
      replacement: fileURLToPath(new URL("./tauri.ts", import.meta.url)),
    }],
  },
  server: { watch: { ignored: ["**/src-tauri/**", "**/storybook-static/**"] } },
});
