import { resolve } from "node:path";
import tailwindcss from "@tailwindcss/vite";
import { tanstackRouter } from "@tanstack/router-plugin/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

// The server the dev proxy forwards to (`cargo run -p service`, or `just dev`).
const backend = process.env.BACKEND_URL ?? "http://127.0.0.1:8080";

export default defineConfig({
  plugins: [
    // File-based routes: src/routes/** -> src/routeTree.gen.ts (committed).
    tanstackRouter({ target: "react", autoCodeSplitting: true }),
    react(),
    tailwindcss(),
  ],
  resolve: {
    alias: { "@": resolve(import.meta.dirname, "./src") },
  },
  server: {
    // kind:site:begin
    // Behind the dev Caddy (dev/Caddyfile) the app is reached as
    // app.<slug>.localhost:8800; Vite refuses hosts it was not told about.
    allowedHosts: [".localhost"],
    // kind:site:end
    // In development the browser talks to Vite only, and Vite forwards the
    // server's paths. Same origin as in production, so there is no CORS and
    // no API URL to configure anywhere.
    proxy: {
      "/api": backend,
      "/oauth": backend,
      "/health": backend,
    },
  },
  build: {
    // Hashed files go to assets/: the server caches that folder forever.
    assetsDir: "assets",
    // kind:site:begin
    // Two outputs: the app (index.html) and the public site's stylesheet,
    // which the server renders pages with. The manifest tells the server the
    // stylesheet's hashed name (dist/.vite/manifest.json).
    manifest: true,
    rolldownOptions: {
      input: {
        app: resolve(import.meta.dirname, "index.html"),
        site: resolve(import.meta.dirname, "src/site.css"),
      },
    },
    // kind:site:end
    // Everything in dist/ is embedded in the server binary and public.
    sourcemap: false,
  },
  test: {
    environment: "jsdom",
    include: ["src/**/*.test.{ts,tsx}", "scripts/**/*.test.mjs"],
    setupFiles: ["src/test-setup.ts"],
    restoreMocks: true,
    // `just coverage`: the summary feeds the README badge (docs/badges).
    coverage: {
      provider: "v8",
      include: ["src/**/*.{ts,tsx}"],
      exclude: ["src/**/*.test.{ts,tsx}", "src/**/*.gen.ts", "src/test-setup.ts"],
      reporter: ["json-summary", "text-summary", "html"],
      reportsDirectory: "coverage",
    },
  },
});
