import type { Page } from "@playwright/test";
import { SHORT_TTL_SECONDS } from "../playwright.config";
import { expect, login, signIn, test, unique } from "./fixtures";

// This file runs against a server whose access tokens live a few seconds
// (TEST_ACCESS_TOKEN_TTL_SECS), so tokens really expire while the test
// runs. Nothing about time is faked.
const EXPIRED = (SHORT_TTL_SECONDS + 0.5) * 1000;

/** The grant type of every token request these pages make from now on. */
function countTokenRequests(pages: Page[]) {
  const seen: string[] = [];
  for (const page of pages) {
    page.on("request", (request) => {
      if (request.url().endsWith("/oauth/token"))
        seen.push(new URLSearchParams(request.postData() ?? "").get("grant_type") ?? "");
    });
  }
  return seen;
}

test("work continues after the access token expires, without the person noticing", async ({ page }) => {
  await signIn(page, "/app/notes/new");
  const tokenRequests = countTokenRequests([page]);
  const title = unique("Tras caducar");

  await page.waitForTimeout(EXPIRED);
  await page.getByLabel("Título").fill(title);
  await page.getByRole("button", { name: "Guardar la nota" }).click();

  await expect(page.getByRole("heading", { level: 1, name: title })).toBeVisible();
  // One refresh served the command and the page load that followed.
  expect(tokenRequests).toEqual(["refresh_token"]);
});

test("two tabs whose tokens expire together both keep working (refresh tokens rotate)", async ({
  context,
}) => {
  // The heading is there before the notes are. Only the loaded list proves the
  // tab got its token, so that the next wait outlives it.
  const loaded = (page: Page) =>
    expect(page.getByRole("region", { name: "Notas" })).toHaveAttribute("aria-busy", "false");
  const one = await context.newPage();
  await signIn(one, "/app/notes");
  await loaded(one);
  const two = await context.newPage();
  await two.goto("/app/notes");
  await loaded(two);
  const tokenRequests = countTokenRequests([one, two]);

  // Several rounds: one lucky ordering must not be enough to pass.
  for (let round = 1; round <= 3; round++) {
    await one.waitForTimeout(EXPIRED);
    await Promise.all([one.reload(), two.reload()]);
    for (const page of [one, two]) {
      await loaded(page);
      await expect(page).toHaveURL(/\/app\/notes$/);
    }
    // The tab that waited for the lock found the other tab's new tokens.
    expect(tokenRequests, `round ${round}`).toEqual(Array(round).fill("refresh_token"));
  }
});

test("when the server no longer accepts the refresh token the person is asked to sign in again, and returns to where they were", async ({
  page,
}) => {
  await signIn(page, "/app/notes");
  await expect(page.getByRole("heading", { level: 1, name: "Notas" })).toBeVisible();
  // What "signed out everywhere" or a 30-day absence looks like to this tab.
  await page.evaluate(() => {
    const stored = JSON.parse(window.localStorage.getItem("hub.session") as string);
    window.localStorage.setItem("hub.session", JSON.stringify({ ...stored, refreshToken: "revoked" }));
  });

  await page.waitForTimeout(EXPIRED);
  await page.reload();

  await expect(page).toHaveURL(/\/login\?next=%2Fapp%2Fnotes$/);
  await expect(page.getByText("Tu sesión ha caducado.")).toBeVisible();
  await login(page);
  await expect(page).toHaveURL(/\/app\/notes$/);
  await expect(page.getByRole("heading", { level: 1, name: "Notas" })).toBeVisible();
});
