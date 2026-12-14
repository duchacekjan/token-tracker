import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";

export default defineConfig({
  root: "src/display",
  plugins: [svelte()],
  build: { outDir: "../../dist/remote", emptyOutDir: true },
});
