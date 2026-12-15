import { createMany, expect, signIn, test } from "./fixtures";

// This file runs alone against a server of its own, whose database starts
// empty: the only place where "there are no notes yet" is true, and where
// filling a page of the list is nobody else's problem.
test.describe.configure({ mode: "serial" });

test("an empty product says what will appear and offers the first action", async ({ page }) => {
  await signIn(page, "/app/notes");
  await expect(page.getByText("Aún no hay notas")).toBeVisible();
  await expect(page.getByText("Escribe la primera y aparecerá aquí.")).toBeVisible();

  await page.getByRole("main").getByRole("link", { name: "Escribir una nota" }).click();
  await page.getByLabel("Título").fill("La primera");
  await page.getByRole("button", { name: "Guardar la nota" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "La primera" })).toBeVisible();

  await page.goto("/app/notes");
  await expect(page.getByText("Aún no hay notas")).toBeHidden();
  await expect(page.getByRole("link", { name: /La primera/ })).toBeVisible();
});

test.describe("a list longer than a page", () => {
  test.use({ expectedErrors: [/ERR_CONNECTION_REFUSED/] });

  // scenario: notes / Si tengo muchas notas, las veo por partes
  test("more notes are loaded on demand, and a failure keeps the ones already here", async ({ page }) => {
    const titles = Array.from({ length: 60 }, (_, n) => `Nota número ${n + 1}.`);
    await createMany(page, "note", titles);
    await signIn(page, "/app/notes");
    const rows = page.getByRole("region", { name: "Notas" }).getByRole("listitem");
    const more = page.getByRole("button", { name: "Cargar más" });
    await expect(rows).toHaveCount(50);
    await expect(rows.first()).toContainText("Nota número 60.");

    // The next page fails: it says so under the rows, which stay.
    await page.route("**/api/notes?cursor=*", (route) => route.abort("connectionrefused"));
    await more.click();
    const busy = page.getByRole("button", { name: "Cargando…" });
    await expect(busy).toBeDisabled();
    await expect(busy).toHaveAttribute("aria-busy", "true");
    const alert = page.getByRole("alert");
    await expect(alert).toContainText("No he podido cargar más notas.", { timeout: 15_000 });
    await expect(rows).toHaveCount(50);
    await expect(page.getByText("No he podido cargar las notas.")).toHaveCount(0);

    await page.unroute("**/api/notes?cursor=*");
    await page.getByRole("button", { name: "Reintentar" }).click();
    // The 60, and the one the test above wrote: each once, newest first.
    await expect(rows).toHaveCount(61);
    await expect(alert).toHaveCount(0);
    await expect(more).toHaveCount(0);
    const shown = await rows.locator("span.font-medium").allTextContents();
    expect(shown).toEqual([...titles.toReversed(), "La primera"]);

    // After a command every page on screen is asked again: nothing is lost or repeated.
    await rows.filter({ hasText: "Nota número 1." }).getByRole("link").click();
    await page.getByRole("button", { name: "Borrar" }).click();
    await page.getByRole("dialog").getByRole("button", { name: "Borrar" }).click();
    await expect(page).toHaveURL(/\/app\/notes$/);
    await expect(rows).toHaveCount(60);
    await expect(rows.filter({ hasText: "Nota número 1." })).toHaveCount(0);

    // If that fails, what was on screen stays, with the failure above it.
    await page.route("**/api/notes", (route) => route.abort("connectionrefused"));
    await rows.filter({ hasText: "Nota número 2." }).getByRole("link").click();
    await page.getByRole("button", { name: "Borrar" }).click();
    await page.getByRole("dialog").getByRole("button", { name: "Borrar" }).click();
    await expect(alert).toContainText("No he podido cargar las notas.", { timeout: 15_000 });
    await expect(rows).toHaveCount(60);
    await page.unroute("**/api/notes");
    await alert.getByRole("button", { name: "Reintentar" }).click();
    await expect(rows).toHaveCount(59);
    await expect(alert).toHaveCount(0);
  });

  test("more files are loaded on demand", async ({ page }) => {
    await createMany(
      page,
      "file",
      Array.from({ length: 51 }, (_, n) => `archivo-${n + 1}.txt`),
    );
    await signIn(page, "/app/files");
    const rows = page.getByRole("region", { name: "Archivos" }).getByRole("listitem");
    await expect(rows).toHaveCount(50);
    await page.getByRole("button", { name: "Cargar más" }).click();
    await expect(rows).toHaveCount(51);
    await expect(rows.last()).toContainText("archivo-1.txt");
    await expect(page.getByRole("button", { name: "Cargar más" })).toHaveCount(0);
  });
});
