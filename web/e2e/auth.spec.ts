import { ADMIN, expect, login, openUserMenu, signIn, test } from "./fixtures";

test("the front page leads to the login, and the login into the shell", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("heading", { level: 1, name: "Starter" })).toBeVisible();
  await page.getByRole("link", { name: "Entrar" }).click();

  await expect(page).toHaveURL(/\/login$/);
  await login(page);

  await expect(page).toHaveURL(/\/app$/);
  await expect(page.getByRole("heading", { level: 1, name: "Te doy la bienvenida" })).toBeVisible();
  await expect(page.getByRole("navigation", { name: "Navegación" })).toBeVisible();

  // Signed in, the front page offers the way back in instead of the login.
  await page.goto("/");
  await expect(page.getByRole("link", { name: "Entrar" })).toHaveCount(0);
  await page.getByRole("link", { name: "Ir a la app" }).click();
  await expect(page).toHaveURL(/\/app$/);
});

test("the front page is not for search engines", async ({ page }) => {
  await page.goto("/");
  await expect(page.locator('meta[name="robots"]')).toHaveAttribute("content", /noindex/);
});

test("a deep link survives the login", async ({ page }) => {
  await page.goto("/app/notes");
  await expect(page).toHaveURL(/\/login\?next=%2Fapp%2Fnotes$/);
  await expect(page.getByRole("heading", { level: 1, name: "Entra en tu cuenta" })).toBeVisible();

  await login(page);

  await expect(page).toHaveURL(/\/app\/notes$/);
  await expect(page.getByRole("heading", { level: 1, name: "Notas" })).toBeVisible();
});

test("the session survives a reload", async ({ page }) => {
  await signIn(page, "/app/notes");
  await page.reload();
  await expect(page.getByRole("heading", { level: 1, name: "Notas" })).toBeVisible();
});

test("a wrong password says so without saying which part was wrong", async ({ page }) => {
  await page.goto("/login");
  await login(page, ADMIN.email, "not the password at all");

  await expect(page.getByRole("alert")).toHaveText("El correo o la contraseña no coinciden.");
  await expect(page).toHaveURL(/\/login$/);
  expect(await page.evaluate(() => window.localStorage.getItem("hub.session"))).toBeNull();
});

test("the form checks what it can before asking the server", async ({ page }) => {
  let asked = false;
  page.on("request", (request) => {
    if (request.url().includes("/oauth/token")) asked = true;
  });
  await page.goto("/login");
  await page.getByLabel("Correo electrónico").fill("no-es-un-correo");
  await page.getByRole("button", { name: "Entrar" }).click();

  await expect(page.getByText("Escribe un correo válido.")).toBeVisible();
  await expect(page.getByText("Rellena este campo.")).toBeVisible();
  expect(asked).toBe(false);
});

test("`next` cannot send the person to another site", async ({ page }) => {
  for (const hostile of ["//evil.example", "https://evil.example/", "/\\evil.example"]) {
    await page.goto(`/login?next=${encodeURIComponent(hostile)}`);
    await login(page);
    await expect(page).toHaveURL(/127\.0\.0\.1:\d+\/app$/);
    await openUserMenu(page);
    await page.getByRole("menuitem", { name: "Salir" }).click();
    await expect(page).toHaveURL(/127\.0\.0\.1:\d+\/$/);
  }
});

test("signing out revokes the session on the server: a copy of its tokens no longer works", async ({
  page,
  request,
}) => {
  await signIn(page);
  const stolen = (await page.evaluate(() => window.localStorage.getItem("hub.session"))) as string;
  const revoked = page.waitForResponse((response) => response.url().endsWith("/oauth/revoke"));

  await openUserMenu(page);
  await page.getByRole("menuitem", { name: "Salir" }).click();

  await expect(page).toHaveURL(/\/$/);
  await expect(page.getByRole("link", { name: "Entrar" })).toBeVisible();
  expect((await revoked).status()).toBe(200);
  expect(await page.evaluate(() => window.localStorage.getItem("hub.session"))).toBeNull();

  // The refresh token is dead on the server...
  const { refreshToken } = JSON.parse(stolen);
  const refresh = await request.post("/oauth/token", {
    form: { grant_type: "refresh_token", refresh_token: refreshToken },
  });
  expect(refresh.status()).toBe(400);

  // ...so a browser holding the copy, once its access token is spent, is sent to sign in.
  await page.evaluate((value) => {
    const tokens = JSON.parse(value);
    window.localStorage.setItem("hub.session", JSON.stringify({ ...tokens, expiresAt: 0 }));
  }, stolen);
  await page.goto("/app/notes");
  await expect(page).toHaveURL(/\/login\?next=%2Fapp%2Fnotes$/);
  await expect(page.getByRole("status")).toContainText("Tu sesión ha caducado.");
});

test.describe("sign-out with the server unreachable", () => {
  test.use({ expectedErrors: [/ERR_CONNECTION_REFUSED|ERR_FAILED/] });

  test("still signs out on this device", async ({ page }) => {
    await signIn(page);
    await page.route("**/oauth/revoke", (route) => route.abort("connectionrefused"));
    await openUserMenu(page);
    await page.getByRole("menuitem", { name: "Salir" }).click();
    await expect(page).toHaveURL(/\/$/);
    expect(await page.evaluate(() => window.localStorage.getItem("hub.session"))).toBeNull();
  });
});

test("signing out in one tab signs out the other", async ({ context }) => {
  const one = await context.newPage();
  await signIn(one);
  const two = await context.newPage();
  await two.goto("/app/notes");
  await expect(two.getByRole("heading", { level: 1, name: "Notas" })).toBeVisible();

  await openUserMenu(one);
  await one.getByRole("menuitem", { name: "Salir" }).click();

  await expect(one).toHaveURL(/\/$/);
  await expect(two).toHaveURL(/\/$/);
  // "Back" does not show the signed-in page again.
  await one.goBack();
  await expect(one).toHaveURL(/\/login|\/$/);
});

test("someone already signed in does not see the login page", async ({ page }) => {
  await signIn(page);
  await page.goto("/login");
  await expect(page).toHaveURL(/\/app$/);
});

test("a path no route knows gets the app's own not-found page", async ({ page }) => {
  const response = await page.goto("/no/such/page");
  expect(response?.status()).toBe(200);
  await expect(page.getByRole("heading", { level: 1, name: "No encuentro esta página" })).toBeVisible();
  await page.getByRole("link", { name: "Ir al inicio" }).click();
  await expect(page).toHaveURL(/127\.0\.0\.1:\d+\/$/);
});
