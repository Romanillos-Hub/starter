import { resolve } from "node:path";
import tailwindcss from "@tailwindcss/vite";
import { tanstackRouter } from "@tanstack/router-plugin/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

// The server the dev proxy forwards to (`cargo run -p server`, or `just dev`).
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
    // Everything in dist/ is embedded in the server binary and public.
    sourcemap: false,
  },
  test: {
    environment: "jsdom",
    include: ["src/**/*.test.{ts,tsx}", "scripts/**/*.test.mjs"],
    setupFiles: ["src/test-setup.ts"],
    restoreMocks: true,
  },
});
