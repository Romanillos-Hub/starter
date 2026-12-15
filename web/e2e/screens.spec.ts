import type { Page } from "@playwright/test";
import { expect, login, openUserMenu, shortFirstPage, signIn, test, writeNote } from "./fixtures";

// Screenshots of every page and state, to look at, not to compare:
// `just web-screens` (or `SCREENS_DIR=/some/dir pnpm e2e screens`).
// Skipped in a normal run. One file per page, scheme and device:
// <page>-<light|dark>-<desktop|phone>.png
const dir = process.env.SCREENS_DIR;

const devices = [
  ["desktop", { width: 1280, height: 800 }],
  ["phone", { width: 390, height: 844 }],
] as const;

for (const scheme of ["light", "dark"] as const) {
  for (const [device, viewport] of devices) {
    test.describe(`${scheme} ${device}`, () => {
      test.skip(!dir, "set SCREENS_DIR to take screenshots");
      // Reduced motion: dialogs and menus are captured open, not mid-animation.
      test.use({ colorScheme: scheme, viewport, reducedMotion: "reduce" });

      const shot = async (page: Page, name: string) => {
        await page.evaluate(() => document.fonts.ready);
        await page.screenshot({ path: `${dir}/${name}-${scheme}-${device}.png`, fullPage: true });
      };

      test("signed out: front page and login", async ({ page }) => {
        // The app's "/": its own front page in an app-only project, the
        // login (through /app) when the project has a public site.
        await page.goto("/");
        await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
        await shot(page, "app-root");

        await page.goto("/login");
        await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
        await shot(page, "login");

        await login(page, "nadie@example.org", "not the password");
        await expect(page.getByRole("alert")).toBeVisible();
        await shot(page, "login-error");

        await page.goto("/no-existe");
        await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
        await shot(page, "not-found");
      });

      test("signed in: home, notes and their states", async ({ page }) => {
        await signIn(page);
        await shot(page, "home");

        await openUserMenu(page);
        await shot(page, "user-menu");
        await page.keyboard.press("Escape");

        await page.goto("/app/notes/new");
        await page.getByRole("button", { name: "Guardar la nota" }).click();
        await expect(page.getByLabel("Título")).toHaveAttribute("aria-invalid", "true");
        await shot(page, "note-new-invalid");

        await writeNote(
          page,
          "Ideas para el huerto",
          "Tomates en marzo.\nRegar al atardecer.\n\nPreguntar a Rosa por las semillas de calabaza.",
        );
        await shot(page, "note-saved");

        await page.getByRole("link", { name: "Editar" }).click();
        await expect(page.getByRole("button", { name: "Guardar los cambios" })).toBeVisible();
        await shot(page, "note-edit");

        await page.goBack();
        await page.getByRole("button", { name: "Borrar" }).click();
        const dialog = page.getByRole("dialog");
        await expect(dialog).toBeVisible();
        await shot(page, "note-delete");
        await dialog.getByRole("button", { name: "Cancelar" }).click();

        await page.goto("/app/notes");
        await expect(page.getByRole("link", { name: /Ideas para el huerto/ }).first()).toBeVisible();
        await shot(page, "notes");

        for (const title of ["Llamar a Rosa", "La compra"]) await writeNote(page, title, "Sin prisa.");
        await shortFirstPage(page, 2);
        await page.goto("/app/notes");
        await expect(page.getByRole("button", { name: "Cargar más" })).toBeVisible();
        await shot(page, "notes-more");
        await page.route("**/api/notes?cursor=*", (route) => route.fulfill({ status: 404 }));
        await page.getByRole("button", { name: "Cargar más" }).click();
        await expect(page.getByRole("alert")).toBeVisible();
        await shot(page, "notes-more-failed");

        await page.goto("/app/notes/00000000-0000-7000-8000-000000000000");
        await expect(page.getByRole("heading", { level: 1, name: "No encuentro esa nota" })).toBeVisible();
        await shot(page, "note-not-found");

        await page.goto("/app/no-existe");
        await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
        await shot(page, "app-not-found");
      });
      // kind:site:begin

      test("public site", async ({ page }) => {
        // The site answers on its own host: localhost, where the app is 127.0.0.1.
        const site = String(test.info().project.use.baseURL).replace("127.0.0.1", "localhost");
        for (const [path, name] of [
          ["/", "site-home"],
          ["/sobre", "site-about"],
          ["/contacto", "site-contact"],
          ["/aviso-legal", "site-legal"],
          ["/no-existe", "site-not-found"],
        ] as const) {
          await page.goto(`${site}${path}`);
          await expect(page.getByRole("main")).toBeVisible();
          await shot(page, name);
        }
      });
      // kind:site:end
    });
  }
}
