import AxeBuilder from "@axe-core/playwright";
import type { Page } from "@playwright/test";
import { expect, test } from "./fixtures";

/**
 * The public site (site/ and crates/port/src/site), rendered by the real server on its own
 * host: http://localhost:<port> here, while the app answers on 127.0.0.1.
 * No JavaScript of ours runs on these pages; the browser checks what the
 * server's unit tests cannot: the stylesheet and fonts load under the CSP,
 * the pages pass the accessibility check, and the form works with a person
 * at the keyboard.
 */

async function expectNoA11yViolations(page: Page, where: string) {
  const results = await new AxeBuilder({ page })
    .withTags(["wcag2a", "wcag2aa", "wcag21aa", "wcag22aa"])
    .analyze();
  expect(
    results.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target).join(" | ")}`),
    where,
  ).toEqual([]);
}

for (const scheme of ["light", "dark"] as const) {
  test(`pages pass the accessibility check (${scheme})`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme });
    const pages: [string, string][] = [
      ["/", "Starter"],
      ["/sobre", "Sobre esta web"],
      ["/aviso-legal", "Aviso legal"],
      ["/contacto", "Contacto"],
      ["/no-existe", "No encuentro esta página"],
    ];
    for (const [path, heading] of pages) {
      await page.goto(path);
      await expect(page.getByRole("heading", { name: heading }).first()).toBeVisible();
      await expectNoA11yViolations(page, `${path} (${scheme})`);
    }
  });
}

test("the brand stylesheet and fonts load under the security policy", async ({ page }) => {
  await page.goto("/");
  await page.evaluate(() => document.fonts.ready);
  const font = await page.evaluate(() => getComputedStyle(document.body).fontFamily);
  expect(font).toContain("Inter");
  expect(await page.evaluate(() => document.fonts.check('16px "Inter"'))).toBe(true);
});

test("the first Tab reaches the skip link, which jumps to the content", async ({ page }) => {
  await page.goto("/privacidad");
  await page.keyboard.press("Tab");
  const skip = page.getByRole("link", { name: "Saltar al contenido" });
  await expect(skip).toBeFocused();
  await expect(skip).toBeInViewport();
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(/#contenido$/);
});

test("a person sends the contact form", async ({ page }) => {
  await page.goto("/contacto");
  // The honeypot exists for bots but is off screen and out of the tab order.
  await expect(page.locator("#website")).not.toBeInViewport();
  await page.getByLabel("Nombre").fill("Ana");
  await page.getByLabel("Correo electrónico").fill("ana@example.es");
  await page.getByLabel("Mensaje").fill("Quiero saber cómo colaborar.");
  // A person takes more than the 3 s the server asks for.
  await page.waitForTimeout(3_200);
  await page.getByRole("button", { name: "Enviar mensaje" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Mensaje enviado" })).toBeVisible();
});

test("a field left wrong is marked and keeps what was written", async ({ page }) => {
  await page.goto("/contacto");
  await page.getByLabel("Nombre").fill("Ana");
  await page.getByLabel("Correo electrónico").fill("ana-sin-arroba");
  await page.getByLabel("Mensaje").fill("Hola");
  await page.waitForTimeout(3_200);
  await page.getByRole("button", { name: "Enviar mensaje" }).click();
  const email = page.getByLabel("Correo electrónico");
  await expect(email).toHaveAttribute("aria-invalid", "true");
  await expect(email).toHaveAccessibleDescription("Revisa el correo: lo necesito para responderte.");
  await expect(page.getByLabel("Mensaje")).toHaveValue("Hola");
});

test("www goes to the site; the app host is a different site, kept out of search", async ({
  page,
  request,
  baseURL,
}) => {
  const port = new URL(baseURL as string).port;
  await page.goto(`http://www.localhost:${port}/privacidad`);
  await expect(page).toHaveURL(`http://localhost:${port}/privacidad`);

  const site = await request.get("/robots.txt");
  expect(await site.text()).toContain(`Sitemap: http://localhost:${port}/sitemap.xml`);
  const app = await request.get(`http://127.0.0.1:${port}/robots.txt`);
  expect(await app.text()).toBe("User-agent: *\nDisallow: /\n");
});

test("Entrar in the header leads into the app, in the site's language, and the login leads back", async ({
  page,
  baseURL,
}) => {
  const port = new URL(baseURL as string).port;
  await page.goto("/sobre");
  const enter = page.getByRole("navigation", { name: "Principal" }).getByRole("link", { name: "Entrar" });
  await expect(enter).toHaveAttribute("href", `http://127.0.0.1:${port}/app?lang=es`);
  await enter.click();

  // The app keeps the site's language and takes ?lang= out of the address.
  await expect(page).toHaveURL(`http://127.0.0.1:${port}/login?next=%2Fapp`);
  await expect(page.getByRole("heading", { level: 1, name: "Entra en tu cuenta" })).toBeVisible();

  await page.getByRole("link", { name: "Ir a la web de Starter" }).click();
  await expect(page).toHaveURL(`http://localhost:${port}/`);
});
