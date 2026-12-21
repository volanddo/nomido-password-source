import fs from "node:fs";
import path from "node:path";
import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";

const webBuildId = process.env.VITE_WEB_BUILD_ID ?? process.env.WEB_BUILD_ID ?? "dev";

function emitVersionJsonPlugin(): Plugin {
  return {
    name: "nomido-emit-version-json",
    writeBundle(options) {
      const outDir = options.dir ? path.resolve(options.dir) : path.resolve("dist");
      fs.mkdirSync(outDir, { recursive: true });
      fs.writeFileSync(
        path.join(outDir, "version.json"),
        `${JSON.stringify({ version: "2026.1.0" })}\n`,
        "utf8",
      );
    },
  };
}

export default defineConfig({
  plugins: [react(), emitVersionJsonPlugin()],
  define: {
    "import.meta.env.VITE_WEB_BUILD_ID": JSON.stringify(webBuildId),
  },
  server: {
    port: 5173,
    proxy: {
      "/api": "http://localhost:8080",
      "/identity": "http://localhost:8080",
      "/__nomido": "http://localhost:8080",
    },
  },
});
