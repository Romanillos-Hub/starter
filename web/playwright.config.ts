import { defineConfig, devices } from "@playwright/test";

/**
 * Browser tests run against the REAL server binary with the built frontend
 * (a debug build reads web/dist from disk), never against the Vite dev
 * server or a mocked API: what is tested is what ships (same origin, same
 * headers, same token rules).
 *
 * Run `pnpm build` first. Two servers start, each on a database created for
 * this run (web/.e2e/, deleted at start), with the first admin made from
 * BOOTSTRAP_ADMIN_*: the main one, shared by every test, and a fresh one
 * that only the "first run" test touches, so it can see an empty product.
 */
const MAIN = 4820;
const FRESH = 4821;
export const ADMIN = { email: "admin@starter.test", password: "correct horse battery staple" };

const server = (port: number, db: string) => ({
  command: `sh -c 'mkdir -p web/.e2e && rm -f web/.e2e/${db}* && exec cargo run --quiet -p service'`,
  cwd: "..",
  url: `http://127.0.0.1:${port}/healthz`,
  env: {
    HTTP_ADDR: `127.0.0.1:${port}`,
    // A libSQL or Postgres project gets its databases from
    // web/scripts/with-e2e-db.sh (just web-test); SQLite, a file per server.
    DATABASE_URL:
      process.env[`E2E_DATABASE_URL_${db.replace(".db", "").toUpperCase()}`] ?? `sqlite:web/.e2e/${db}`,
    AUTH_ISSUER: `http://127.0.0.1:${port}`,
    BOOTSTRAP_ADMIN_EMAIL: ADMIN.email,
    BOOTSTRAP_ADMIN_PASSWORD: ADMIN.password,
    // kind:site:begin
    // Two hosts on one port: the app on 127.0.0.1, the public site on
    // localhost (and its twin www.localhost; Chromium resolves *.localhost).
    SITE_URL: `http://localhost:${port}`,
    APP_URL: `http://127.0.0.1:${port}`,
    // kind:site:end
    RATE_LIMIT_PER_MINUTE: "0",
    AUTH_RATE_LIMIT_PER_MINUTE: "0",
    LOG_LEVEL: "warn",
  },
  reuseExistingServer: false,
  timeout: 600_000,
});

export default defineConfig({
  testDir: "e2e",
  fullyParallel: true,
  forbidOnly: true,
  reporter: [["list"]],
  use: { locale: "es-ES", trace: "retain-on-failure" },
  webServer: [server(MAIN, "main.db"), server(FRESH, "fresh.db")],
  projects: [
    {
      name: "app",
      testIgnore: /(first-run|site)\.spec\.ts/,
      use: { ...devices["Desktop Chrome"], baseURL: `http://127.0.0.1:${MAIN}` },
    },
    {
      name: "first-run",
      testMatch: /first-run\.spec\.ts/,
      use: { ...devices["Desktop Chrome"], baseURL: `http://127.0.0.1:${FRESH}` },
    },
    // kind:site:begin
    {
      name: "site",
      testMatch: /site\.spec\.ts/,
      use: { ...devices["Desktop Chrome"], baseURL: `http://localhost:${MAIN}` },
    },
    // kind:site:end
  ],
});
