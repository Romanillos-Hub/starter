import { type BrowserContext, test as base, expect, type Page } from "@playwright/test";
import { ADMIN } from "../playwright.config";
import { type IdPrefix, newId } from "../src/lib/prefixed-id";

export { ADMIN };

/** Where signing out leads: the app's front page, or the login when the public site is the front door. */
// kind:site:begin
export const SIGNED_OUT = /127\.0\.0\.1:\d+\/login$/;
// kind:site:end
// kind:app:enable export const SIGNED_OUT = /127\.0\.0\.1:\d+\/$/;

interface Fixtures {
  /** Console errors this test causes on purpose. Everything else fails the test. */
  expectedErrors: RegExp[];
  cleanConsole: undefined;
}

/**
 * Every test signs in as the first admin (BOOTSTRAP_ADMIN_*): the starter
 * has no sign-up and no way to create users over the API. Tests stay
 * independent by naming what they create uniquely (`unique()`) and looking
 * only at that; the admin sees every note, so "the list is empty" is tested
 * on a server of its own (first-run.spec.ts).
 */
export const test = base.extend<Fixtures>({
  expectedErrors: [[], { option: true }],
  // Every test fails if any page logged an error or broke the security
  // policy: a library that needs a looser policy shows up here first.
  cleanConsole: [
    async ({ context, expectedErrors }, use) => {
      const problems = watch(context);
      await use(undefined);
      const unexpected = problems.filter((text) => !expectedErrors.some((pattern) => pattern.test(text)));
      expect(unexpected, "console errors and Content-Security-Policy violations").toEqual([]);
    },
    { auto: true },
  ],
});

/** Collect what must never happen on any page of this context. */
export function watch(context: BrowserContext): string[] {
  const problems: string[] = [];
  const attach = (page: Page) => {
    page.on("pageerror", (error) => problems.push(`uncaught: ${error.message}`));
    page.on("console", (message) => {
      if (message.type() !== "error") return;
      const text = message.text();
      // The browser logs every refused request; a 4xx is an answer, not a fault.
      if (/Failed to load resource.*\b(400|401|403|404|409|422|429)\b/.test(text)) return;
      problems.push(`console: ${text}`);
    });
  };
  context.pages().forEach(attach);
  context.on("page", attach);
  return problems;
}

export async function login(page: Page, email = ADMIN.email, password = ADMIN.password) {
  await page.getByLabel("Correo electrónico").fill(email);
  await page.getByLabel("Contraseña").fill(password);
  await page.getByRole("button", { name: "Entrar" }).click();
}

/** Sign in from the login page and wait for the shell. */
export async function signIn(page: Page, path = "/app") {
  await page.goto(`/login?next=${encodeURIComponent(path)}`);
  await login(page);
  await expect(page.getByRole("button", { name: "Tu cuenta" })).toBeVisible();
}

/** A title nobody else's test will use. */
export function unique(prefix: string): string {
  return `${prefix} ${Math.random().toString(36).slice(2, 8)}`;
}

/** Write a note through the form and wait for its page. Returns its id. */
export async function writeNote(page: Page, title: string, body = ""): Promise<string> {
  await page.goto("/app/notes/new");
  await page.getByLabel("Título").fill(title);
  if (body) await page.getByLabel("Texto").fill(body);
  await page.getByRole("button", { name: "Guardar la nota" }).click();
  await expect(page.getByRole("heading", { level: 1, name: title })).toBeVisible();
  return page.url().split("/").pop() as string;
}

/** Register an organization through the form and wait for its page. Returns its id. */
export async function registerOrganization(page: Page, name: string): Promise<string> {
  await page.goto("/app/organizations/new");
  await page.getByLabel("Nombre").fill(name);
  await page.getByRole("button", { name: "Registrar la organización" }).click();
  await expect(page.getByRole("heading", { level: 1, name })).toBeVisible();
  return page.url().split("/").pop() as string;
}

/** From an organization's page: plan an activity, as a draft, and wait for its page. */
export async function planActivity(
  page: Page,
  title: string,
  { startsAt = "2099-05-03T10:00", places = 10, leader = "Nadie" } = {},
) {
  await page.getByRole("link", { name: "Preparar una actividad" }).click();
  await page.getByLabel("Título").fill(title);
  await page.getByLabel("Empieza").fill(startsAt);
  await page.getByLabel("Plazas").fill(String(places));
  await page.getByLabel("Responsable").selectOption(leader);
  await page.getByRole("button", { name: "Guardar el borrador" }).click();
  await expect(page.getByRole("heading", { level: 1, name: title })).toBeVisible();
}

/**
 * Create many things through the API, in this order: for a list longer than
 * a page. Only on the first-run server: on the shared one they would push
 * the other tests' rows off the first page.
 */
export async function createMany(page: Page, what: Extract<IdPrefix, "note" | "file">, names: string[]) {
  const grant = await page.request.post("/oauth/token", {
    form: { grant_type: "password", username: ADMIN.email, password: ADMIN.password },
  });
  const authorization = `Bearer ${(await grant.json()).access_token}`;
  for (const name of names) {
    const id = newId(what);
    const answer =
      what === "note"
        ? await page.request.post("/api/notes", {
            headers: { authorization, "content-type": "application/vnd.api+json" },
            data: { data: { type: "notes", id, attributes: { title: name, body: "" } } },
          })
        : await page.request.post("/api/files", {
            headers: { authorization },
            multipart: { id, file: { name, mimeType: "text/plain", buffer: Buffer.from(name) } },
          });
    expect(answer.status()).toBe(201);
  }
}

/** The request for any page of the notes but the first. */
export const NEXT_NOTES = /\/api\/notes\?page/;

/** Make the server's first page this short, to see "Cargar más" with few rows. */
export async function shortFirstPage(page: Page, limit: number) {
  await page.route("**/api/notes", (route) =>
    route.request().method() === "GET"
      ? route.continue({ url: `${route.request().url()}?page[size]=${limit}` })
      : route.fallback(),
  );
}

export async function openUserMenu(page: Page) {
  await page.getByRole("button", { name: "Tu cuenta" }).click();
  await expect(page.getByRole("menu")).toBeVisible();
}

export { expect };
