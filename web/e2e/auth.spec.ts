import { ADMIN, expect, login, openUserMenu, SIGNED_OUT, signIn, test } from "./fixtures";

// kind:site:begin
test("the app's front door goes straight in: the login first, then the shell", async ({ page }) => {
  await page.goto("/");
  await expect(page).toHaveURL(/\/login\?next=%2Fapp$/);
  await login(page);

  await expect(page).toHaveURL(/\/app$/);
  await expect(page.getByRole("heading", { level: 1, name: "Te doy la bienvenida" })).toBeVisible();
  await expect(page.getByRole("navigation", { name: "Navegación" })).toBeVisible();

  // Signed in, "/" goes straight to the app.
  await page.goto("/");
  await expect(page).toHaveURL(/\/app$/);
});
// kind:site:end
// kind:app:enable test("the front page leads to the login, and the login into the shell", async ({ page }) => {
// kind:app:enable   await page.goto("/");
// kind:app:enable   await expect(page.getByRole("heading", { level: 1, name: "Starter" })).toBeVisible();
// kind:app:enable   await page.getByRole("link", { name: "Entrar" }).click();
// kind:app:enable   await expect(page).toHaveURL(/\/login$/);
// kind:app:enable   await login(page);
// kind:app:enable   await expect(page).toHaveURL(/\/app$/);
// kind:app:enable   await expect(page.getByRole("heading", { level: 1, name: "Te doy la bienvenida" })).toBeVisible();
// kind:app:enable   await expect(page.getByRole("navigation", { name: "Navegación" })).toBeVisible();
// kind:app:enable   // Signed in, the front page offers the way back in instead of the login.
// kind:app:enable   await page.goto("/");
// kind:app:enable   await expect(page.getByRole("link", { name: "Entrar" })).toHaveCount(0);
// kind:app:enable   await page.getByRole("link", { name: "Ir a la app" }).click();
// kind:app:enable   await expect(page).toHaveURL(/\/app$/);
// kind:app:enable });

test("the app is not for search engines", async ({ page }) => {
  await page.goto("/login");
  await expect(page.locator('meta[name="robots"]')).toHaveAttribute("content", /noindex/);
});

test("signing in, the form stays locked until the app is on screen", async ({ page }) => {
  await page.goto("/login");
  // Slow the code the app's pages load after the login, so the moment
  // between "the server said yes" and "the shell is drawn" is long enough to see.
  await page.route("**/assets/**/*.js", async (route) => {
    await new Promise((resolve) => setTimeout(resolve, 600));
    await route.continue();
  });
  await page.getByLabel("Correo electrónico").fill(ADMIN.email);
  await page.getByLabel("Contraseña").fill(ADMIN.password);
  // From the click on, record every frame in which the login form offers a
  // button that works again.
  await page.evaluate(() => {
    const w = window as unknown as { usable: number };
    w.usable = 0;
    const form = document.querySelector("form");
    form?.addEventListener(
      "submit",
      () => {
        const button = form.querySelector<HTMLButtonElement>('button[type="submit"]');
        const tick = () => {
          if (!button?.isConnected) return; // the login is gone: the app is on screen
          if (!button.disabled) w.usable += 1;
          requestAnimationFrame(tick);
        };
        requestAnimationFrame(tick);
      },
      { once: true },
    );
  });
  await page.getByRole("button", { name: "Entrar" }).click();
  await expect(page.getByRole("button", { name: "Entrando…" })).toBeDisabled();
  await expect(page.getByRole("button", { name: "Tu cuenta" })).toBeVisible();
  expect(await page.evaluate(() => (window as unknown as { usable: number }).usable)).toBe(0);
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
    await expect(page).toHaveURL(SIGNED_OUT);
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

  await expect(page).toHaveURL(SIGNED_OUT);
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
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
    await expect(page).toHaveURL(SIGNED_OUT);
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

  await expect(one).toHaveURL(SIGNED_OUT);
  await expect(two).toHaveURL(SIGNED_OUT);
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
  await expect(page).toHaveURL(/127\.0\.0\.1:\d+\/(login\?next=%2Fapp)?$/);
});
