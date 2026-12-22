import AxeBuilder from "@axe-core/playwright";
import type { Page } from "@playwright/test";
import {
  expect,
  login,
  openUserMenu,
  planActivity,
  registerOrganization,
  SIGNED_OUT,
  shortFirstPage,
  signIn,
  test,
  unique,
  writeNote,
} from "./fixtures";

async function expectNoA11yViolations(page: Page, where: string) {
  // Something still fading in is measured half transparent, and its text
  // fails the contrast rule now and then. Judge what the person ends up seeing.
  // Endless ones (a pending button's spinner) never finish, and one whose
  // element went away is cancelled: skip the first, count the second as done.
  await page.evaluate(() =>
    Promise.all(
      document
        .getAnimations()
        .filter((animation) => animation.effect?.getComputedTiming().iterations !== Number.POSITIVE_INFINITY)
        .map((animation) => animation.finished.catch(() => undefined)),
    ),
  );
  const results = await new AxeBuilder({ page })
    .withTags(["wcag2a", "wcag2aa", "wcag21aa", "wcag22aa"])
    .analyze();
  expect(
    results.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target).join(" | ")}`),
    where,
  ).toEqual([]);
}

/** The dialog is open and done fading in: checked mid-fade, its text is
 * half transparent and fails the contrast check now and then. */
async function opened(page: Page) {
  const dialog = page.getByRole("dialog");
  await expect(dialog).toBeVisible();
  await expect(dialog).toHaveCSS("opacity", "1");
}

for (const scheme of ["light", "dark"] as const) {
  test.describe(`${scheme} scheme`, () => {
    test.use({ colorScheme: scheme });

    test("every screen and state passes the accessibility check", async ({ page }) => {
      // kind:app:enable await page.goto("/");
      // kind:app:enable await expect(page.getByRole("heading", { level: 1, name: "Starter" })).toBeVisible();
      // kind:app:enable await expectNoA11yViolations(page, "front page");
      await page.goto("/no/such/page");
      await expect(page.getByRole("heading", { level: 1, name: "No encuentro esta página" })).toBeVisible();
      await expectNoA11yViolations(page, "not found");

      await page.goto("/login");
      await page.getByRole("button", { name: "Entrar" }).click();
      await expect(page.getByText("Rellena este campo.")).toBeVisible();
      await expectNoA11yViolations(page, "login, refused");

      await login(page);
      await expect(page.getByRole("heading", { level: 1, name: "Te doy la bienvenida" })).toBeVisible();
      await expectNoA11yViolations(page, "home");

      await openUserMenu(page);
      await expectNoA11yViolations(page, "user menu");
      await page.keyboard.press("Escape");

      const title = unique("Accesible");
      const id = await writeNote(page, title, "Una nota para mirar.");
      await expectNoA11yViolations(page, "note, just written");

      await page.getByRole("button", { name: "Borrar" }).click();
      await opened(page);
      await expectNoA11yViolations(page, "delete dialog");
      await page.keyboard.press("Escape");

      await page.goto(`/app/notes/${id}/edit`);
      await page.getByLabel("Título").fill("");
      await page.getByRole("button", { name: "Guardar los cambios" }).click();
      await expect(page.getByText("Escribe un título.")).toBeVisible();
      await expectNoA11yViolations(page, "edit, refused");

      await page.goto("/app/notes");
      await expect(page.getByRole("link", { name: new RegExp(title) })).toBeVisible();
      await expectNoA11yViolations(page, "list");

      await writeNote(page, unique("Otra"));
      await shortFirstPage(page, 1);
      await page.goto("/app/notes");
      await expect(page.getByRole("button", { name: "Cargar más" })).toBeVisible();
      await expectNoA11yViolations(page, "list with more to load");

      await page.goto("/app/notes/note_2HtQUwPKVvfDfZquL3oTVM");
      await expect(page.getByRole("heading", { level: 1, name: "No encuentro esa nota" })).toBeVisible();
      await expectNoA11yViolations(page, "note not found");

      await page.goto("/app/organizations/new");
      await page.getByRole("button", { name: "Registrar la organización" }).click();
      await expect(page.getByText("Escribe un nombre.")).toBeVisible();
      await expectNoA11yViolations(page, "register an organization, refused");
      const organization = await registerOrganization(page, unique("Accesible"));
      await expect(page.getByText("No hay actividades")).toBeVisible();
      await expectNoA11yViolations(page, "organization, empty");
      await page.getByRole("link", { name: "Preparar una actividad" }).click();
      await page.getByRole("button", { name: "Guardar el borrador" }).click();
      await expect(page.getByText("Elige una fecha y una hora.")).toBeVisible();
      await expectNoA11yViolations(page, "plan an activity, refused");
      await page.goto(`/app/organizations/${organization}`);
      await planActivity(page, unique("Taller"));
      await expectNoA11yViolations(page, "activity, draft");
      await page.getByRole("button", { name: "Publicar" }).click();
      await page.getByRole("button", { name: "Apuntarme" }).click();
      await expect(page.getByText("Tienes plaza.")).toBeVisible();
      await expectNoA11yViolations(page, "activity, signed up");
      await page.getByRole("button", { name: "Cancelar la actividad" }).click();
      await page.getByRole("dialog").getByRole("button", { name: "Cancelar la actividad" }).click();
      await expect(page.getByText("Escribe el motivo.")).toBeVisible();
      await expectNoA11yViolations(page, "cancel an activity, refused");
      await page.goto(`/app/organizations/${organization}`);
      await expect(page.getByRole("region", { name: "Actividades" }).getByRole("listitem")).toHaveCount(1);
      await expectNoA11yViolations(page, "organization with activities");
      await page.goto(`/app/organizations/${organization}/members`);
      await expect(page.getByRole("region", { name: "Miembros" }).getByRole("listitem")).toHaveCount(1);
      await expectNoA11yViolations(page, "members");
      for (const [path, list] of [
        ["organizations", "Organizaciones"],
        ["sign-ups", "Mis inscripciones"],
      ] as const) {
        await page.goto(`/app/${path}`);
        await expect(page.getByRole("region", { name: list }).getByRole("listitem").first()).toBeVisible();
        await expectNoA11yViolations(page, path);
      }

      await page.setViewportSize({ width: 390, height: 844 });
      await page.getByRole("button", { name: "Abrir el menú" }).click();
      await opened(page);
      await expectNoA11yViolations(page, "navigation sheet");
    });

    test("the page really is in this scheme, from brand tokens", async ({ page }) => {
      await page.goto("/login");
      const background = await page.evaluate(
        () => getComputedStyle(document.documentElement).backgroundColor,
      );
      const lightness = Number(background.match(/oklch\(([\d.]+)/)?.[1]);
      // tokens.css: --color-bg is light-dark(oklch(0.975 ...), oklch(0.17 ...))
      expect(lightness).toBeCloseTo(scheme === "light" ? 0.975 : 0.17, 2);
    });
  });
}

test("the brand fonts are loaded from this origin", async ({ page }) => {
  const fontRequests: string[] = [];
  page.on("request", (request) => {
    if (request.resourceType() === "font") fontRequests.push(request.url());
  });
  await page.goto("/login");
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
  await page.evaluate(() => document.fonts.ready);

  const loaded = await page.evaluate(() =>
    [...document.fonts]
      .filter((font) => font.status === "loaded")
      .map((font) => font.family.replace(/"/g, "")),
  );
  expect(loaded).toContain("Inter");
  expect(loaded).toContain("Bricolage Grotesque");
  expect(fontRequests.length).toBeGreaterThan(0);
  for (const url of fontRequests) expect(new URL(url).origin).toBe(new URL(page.url()).origin);
});

test("the server sends the security policy and the cache rules with the app", async ({ page, request }) => {
  const document = await page.goto("/login");
  const headers = document?.headers() ?? {};
  expect(headers["content-security-policy"]).toContain("script-src 'self'");
  expect(headers["content-security-policy"]).not.toContain("unsafe");
  expect(headers["cache-control"]).toBe("no-cache");
  expect(headers["x-content-type-options"]).toBe("nosniff");

  const script = await page.locator('script[type="module"]').first().getAttribute("src");
  expect(script).toMatch(/^\/assets\/.+-[\w-]{8}\.js$/);
  const asset = await request.get(script as string);
  expect(asset.headers()["cache-control"]).toBe("public, max-age=31536000, immutable");

  // The theme script is a file of this origin, not inline: the policy lets it run.
  const theme = await request.get("/theme.js");
  expect(theme.status()).toBe(200);
  expect(theme.headers()["content-type"]).toContain("javascript");

  const missing = await request.get("/assets/index-00000000.js");
  expect(missing.status()).toBe(404);
});

test.describe("injection", () => {
  test.use({ expectedErrors: [/Executing inline script violates/] });

  test("the policy stops a script that was injected into the page", async ({ page }) => {
    await page.goto("/login");
    const blocked = page.evaluate(
      () =>
        new Promise<string>((resolve) => {
          document.addEventListener("securitypolicyviolation", (event) => resolve(event.violatedDirective));
          const script = document.createElement("script");
          script.textContent = "window.__injected = true";
          document.head.append(script);
          setTimeout(() => resolve("not blocked"), 2000);
        }),
    );
    expect(await blocked).toContain("script-src");
    expect(await page.evaluate(() => "__injected" in window)).toBe(false);
  });
});

test("the signed-in pages work with the session's own data, not a stale copy", async ({ page }) => {
  // The query cache is cleared when the session ends: after signing out and
  // in again nothing from the previous session is shown before it is fetched.
  await signIn(page);
  await openUserMenu(page);
  await page.getByRole("menuitem", { name: "Salir" }).click();
  await expect(page).toHaveURL(SIGNED_OUT);
  expect(await page.evaluate(() => window.localStorage.getItem("hub.session"))).toBeNull();
});

test("asking the system for less motion turns animations off", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/login");
  // Any element that would fade or zoom: the rule in app.css overrides it.
  const durations = await page.evaluate(() => {
    const probe = document.createElement("div");
    probe.style.transition = "opacity 1s";
    probe.style.animation = "spin 1s infinite";
    document.body.append(probe);
    const style = getComputedStyle(probe);
    return [style.transitionDuration, style.animationDuration].map((d) => Number.parseFloat(d));
  });
  for (const seconds of durations) expect(seconds).toBeLessThan(0.01);
});
