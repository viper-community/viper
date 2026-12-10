import fs from "node:fs";
import path from "node:path";
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import { viteSingleFile } from "vite-plugin-singlefile";

function readEmbeddedChangelog(): string {
  const candidates = [
    path.resolve(__dirname, "../../../CHANGELOG.md"),
    path.resolve(__dirname, "../../CHANGELOG.md"),
  ];
  for (const p of candidates) {
    try {
      if (fs.existsSync(p)) {
        return fs.readFileSync(p, "utf-8");
      }
    } catch {
      // ignore and fall through
    }
  }
  return "";
}

export default defineConfig({
  plugins: [react(), viteSingleFile()],
  define: {
    __EMBEDDED_CHANGELOG_MD__: JSON.stringify(readEmbeddedChangelog()),
  },
  build: {
    target: "es2020",
    assetsInlineLimit: 100000000,
    cssCodeSplit: false,
    minify: true,
    outDir: "dist",
  },
});
