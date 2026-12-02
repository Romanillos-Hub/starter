import { expect, signIn, test, unique, writeNote } from "./fixtures";

test("write a note, find it in the list, read it, edit it and delete it", async ({ page }) => {
  await signIn(page);
  const title = unique("La compra");

  // Write
  await page.goto("/app/notes");
  await page.getByRole("link", { name: "Escribir una nota" }).first().click();
  await page.getByLabel("Título").fill(title);
  await page.getByLabel("Texto").fill("Pan\nLeche");
  await page.getByRole("button", { name: "Guardar la nota" }).click();

  await expect(page.getByRole("heading", { level: 1, name: title })).toBeVisible();
  await expect(page.getByRole("status").filter({ hasText: "He guardado" })).toHaveText(
    `He guardado «${title}».`,
  );
  await expect(page.getByText("Pan\nLeche")).toBeVisible();
  const id = page.url().split("/").pop() as string;
  // The client chose the id: a UUID v7 (version nibble 7).
  expect(id).toMatch(/^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/);

  // List
  await page.getByRole("navigation", { name: "Ruta" }).getByRole("link", { name: "Notas" }).click();
  const row = page.getByRole("link", { name: new RegExp(title) });
  await expect(row).toBeVisible();
  await expect(row).toContainText("Pan");

  // Detail
  await row.click();
  await expect(page).toHaveURL(new RegExp(`/app/notes/${id}$`));
  await expect(page.getByRole("status").filter({ hasText: "He guardado" })).toHaveCount(0);

  // Edit
  await page.getByRole("link", { name: "Editar" }).click();
  await expect(page.getByRole("heading", { level: 1, name: `Editar «${title}»` })).toBeVisible();
  await expect(page.getByLabel("Título")).toHaveValue(title);
  const edited = `${title} y más`;
  await page.getByLabel("Título").fill(edited);
  await page.getByRole("button", { name: "Guardar los cambios" }).click();

  await expect(page).toHaveURL(new RegExp(`/app/notes/${id}$`));
  await expect(page.getByRole("heading", { level: 1, name: edited })).toBeVisible();
  await expect(page.getByRole("status").filter({ hasText: "He guardado" })).toHaveText(
    `He guardado los cambios en «${edited}».`,
  );
  await expect(page.getByRole("navigation", { name: "Ruta" })).toContainText(edited);
  // The notice is said once: a reload does not repeat it.
  await page.reload();
  await expect(page.getByRole("heading", { level: 1, name: edited })).toBeVisible();
  await expect(page.getByRole("status").filter({ hasText: "He guardado" })).toHaveCount(0);

  // Delete: the dialog names the note, and "Cancelar" does nothing.
  await page.getByRole("button", { name: "Borrar" }).click();
  const dialog = page.getByRole("dialog", { name: `¿Borrar «${edited}»?` });
  await expect(dialog).toContainText("No podrás recuperarla.");
  await dialog.getByRole("button", { name: "Cancelar" }).click();
  await expect(dialog).toBeHidden();
  await expect(page.getByRole("heading", { level: 1, name: edited })).toBeVisible();

  await page.getByRole("button", { name: "Borrar" }).click();
  await dialog.getByRole("button", { name: "Borrar" }).click();

  await expect(page).toHaveURL(/\/app\/notes$/);
  await expect(page.getByRole("status").filter({ hasText: "He borrado" })).toHaveText(
    `He borrado «${edited}».`,
  );
  await expect(page.getByRole("link", { name: new RegExp(edited) })).toHaveCount(0);

  // And its address now says so, inside the shell.
  await page.goto(`/app/notes/${id}`);
  await expect(page.getByRole("heading", { level: 1, name: "No encuentro esa nota" })).toBeVisible();
});

test("a note that does not exist is not found inside the shell, saying what was not found", async ({
  page,
}) => {
  await signIn(page);
  for (const id of ["0190f5a0-0000-7000-8000-000000000000", "not-a-note-id"]) {
    await page.goto(`/app/notes/${id}`);
    await expect(page.getByRole("heading", { level: 1, name: "No encuentro esa nota" }), id).toBeVisible();
    await expect(page.getByRole("navigation", { name: "Navegación" })).toBeVisible();
  }
  await page.goto("/app/notes/0190f5a0-0000-7000-8000-000000000000/edit");
  await expect(page.getByRole("heading", { level: 1, name: "No encuentro esa nota" })).toBeVisible();
  await page.getByRole("link", { name: "Ver las notas" }).click();
  await expect(page).toHaveURL(/\/app\/notes$/);
});

test("the form checks the contract's limits before asking the server", async ({ page }) => {
  await signIn(page, "/app/notes/new");
  let asked = false;
  page.on("request", (request) => {
    if (request.method() === "POST" && request.url().endsWith("/api/notes")) asked = true;
  });
  await page.goto("/app/notes/new");
  await page.getByRole("button", { name: "Guardar la nota" }).click();
  await expect(page.getByText("Escribe un título.")).toBeVisible();
  await expect(page.getByLabel("Título")).toHaveAttribute("aria-invalid", "true");

  await page.getByLabel("Título").fill("x".repeat(121));
  await page.getByRole("button", { name: "Guardar la nota" }).click();
  await expect(page.getByText("El título puede tener hasta 120 caracteres.")).toBeVisible();
  expect(asked).toBe(false);
});

test("the server's own refusal is shown translated, under its field", async ({ page }) => {
  await signIn(page, "/app/notes/new");
  await page.goto("/app/notes/new");
  // Send what the form would never send, to get the real 400 from the API.
  await page.route("**/api/notes", async (route) => {
    if (route.request().method() !== "POST") return route.fallback();
    const body = route.request().postDataJSON();
    await route.continue({ postData: JSON.stringify({ ...body, title: "   " }) });
  });
  await page.getByLabel("Título").fill(unique("Válida"));
  await page.getByRole("button", { name: "Guardar la nota" }).click();

  await expect(page.getByRole("alert")).toHaveText("Escribe un título.");
  await expect(page.getByLabel("Título")).toHaveAttribute("aria-invalid", "true");
});

test.describe("offline", () => {
  test.use({ expectedErrors: [/ERR_CONNECTION_REFUSED/] });

  test("when the list cannot be loaded it says so and offers to retry", async ({ page }) => {
    await signIn(page);
    let down = true;
    await page.route("**/api/notes", (route) => (down ? route.abort("connectionrefused") : route.fallback()));
    await page.goto("/app/notes");

    const alert = page.getByRole("alert");
    await expect(alert).toContainText("No he podido cargar las notas.", { timeout: 15_000 });
    await expect(alert).toContainText("No he podido conectar.");
    down = false;
    await alert.getByRole("button", { name: "Reintentar" }).click();
    await expect(page.getByRole("heading", { level: 1, name: "Notas" })).toBeVisible();
    await expect(alert).toBeHidden();
  });
});

test("while the list loads, a skeleton stands in and a screen reader hears why", async ({ page }) => {
  await signIn(page);
  let release: () => void = () => {};
  const held = new Promise<void>((resolve) => {
    release = resolve;
  });
  await page.route("**/api/notes", async (route) => {
    await held;
    await route.fallback();
  });
  await page.goto("/app/notes");
  await expect(page.getByRole("status")).toHaveText("Cargo las notas…");
  await expect(page.locator('[data-slot="skeleton"]').first()).toBeVisible();
  release();
  await expect(page.getByRole("status")).toHaveCount(0);
});

test("long titles and texts do not break the page", async ({ page }) => {
  await signIn(page);
  const title = unique("Palabra".repeat(15));
  await writeNote(page, title, "sinespacios".repeat(200));
  const overflow = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
  expect(overflow).toBeLessThanOrEqual(0);
});
