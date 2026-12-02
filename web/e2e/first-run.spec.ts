import { expect, signIn, test } from "./fixtures";

// This file runs alone against a server of its own, whose database starts
// empty: the only place where "there are no notes yet" is true.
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
