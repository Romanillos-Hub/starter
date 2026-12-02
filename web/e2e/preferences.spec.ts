import type { Page } from "@playwright/test";
import { expect, openUserMenu, signIn, test } from "./fixtures";

const lightness = (page: Page) =>
  page.evaluate(() =>
    Number(getComputedStyle(document.documentElement).backgroundColor.match(/oklch\(([\d.]+)/)?.[1]),
  );

test.describe("theme", () => {
  // The test blocks the app's scripts on purpose, to look at the page without them.
  test.use({ expectedErrors: [/ERR_FAILED/] });

  test("the theme can be forced, is remembered, and is applied before the app starts", async ({ page }) => {
    await signIn(page);
    expect(await lightness(page)).toBeCloseTo(0.975, 2); // the system (light, in this browser)

    await openUserMenu(page);
    await page.getByRole("menuitemradio", { name: "Oscuro" }).click();
    await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
    expect(await lightness(page)).toBeCloseTo(0.17, 2);

    // Before any of the app's JavaScript runs, the page is already dark.
    await page.route("**/assets/*.js", (route) => route.abort());
    await page.reload();
    await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
    expect(await lightness(page)).toBeCloseTo(0.17, 2);
    await page.unroute("**/assets/*.js");
    await page.reload();

    await openUserMenu(page);
    await page.getByRole("menuitemradio", { name: "Como el sistema" }).click();
    await expect(page.locator("html")).not.toHaveAttribute("data-theme", /.+/);
    expect(await lightness(page)).toBeCloseTo(0.975, 2);
  });
});

test.describe("in a dark system", () => {
  test.use({ colorScheme: "dark" });

  test("light can be forced against the system", async ({ page }) => {
    await signIn(page);
    expect(await lightness(page)).toBeCloseTo(0.17, 2);
    await openUserMenu(page);
    await page.getByRole("menuitemradio", { name: "Claro" }).click();
    expect(await lightness(page)).toBeCloseTo(0.975, 2);
  });
});

test("the language can be changed, is remembered, and the page's lang follows", async ({ page }) => {
  await signIn(page);
  await expect(page.locator("html")).toHaveAttribute("lang", "es");

  await openUserMenu(page);
  await page.getByRole("menuitemradio", { name: "English" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Welcome" })).toBeVisible();
  await expect(page.locator("html")).toHaveAttribute("lang", "en");

  await page.reload();
  await expect(page.getByRole("heading", { level: 1, name: "Welcome" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Your account" })).toBeVisible();

  await page.getByRole("button", { name: "Your account" }).click();
  await page.getByRole("menuitemradio", { name: "Español" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Te doy la bienvenida" })).toBeVisible();
});

test.describe("in English", () => {
  test.use({ locale: "en-GB" });

  test("the browser's language is used when nothing was chosen", async ({ page }) => {
    await page.goto("/");
    await expect(page.getByRole("link", { name: "Sign in" })).toBeVisible();
    await expect(page.locator("html")).toHaveAttribute("lang", "en");
  });
});
