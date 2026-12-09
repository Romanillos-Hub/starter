import AxeBuilder from "@axe-core/playwright";
import { expect, signIn, test, unique } from "./fixtures";

// A 1x1 transparent PNG: the server decides "image/png" from these bytes.
const PNG = Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==",
  "base64",
);

test("upload a file, find it, look at it, download it, replace it and delete it", async ({ page }) => {
  await signIn(page);
  const name = `${unique("lista")}.txt`;

  // Upload, from the sidebar's place and the page's action.
  await page.getByRole("navigation", { name: "Navegación" }).getByRole("link", { name: "Archivos" }).click();
  await page.getByRole("link", { name: "Subir un archivo" }).first().click();
  await page.getByLabel("Arrastra un archivo aquí").setInputFiles({
    name,
    mimeType: "application/octet-stream",
    buffer: Buffer.from("Pan\nLeche\n"),
  });
  await expect(page.getByText(name)).toBeVisible();
  await page.getByRole("button", { name: "Subir el archivo" }).click();

  await expect(page.getByRole("heading", { level: 1, name })).toBeVisible();
  await expect(page.getByRole("status").filter({ hasText: "He subido" })).toHaveText(`He subido «${name}».`);
  // The type came from the bytes, not from what the browser said.
  await expect(page.getByLabel("Detalles")).toContainText("text/plain");
  const id = page.url().split("/").pop() as string;

  // The preview reads the text through a signed link of this origin and shows it as text.
  await expect(page.getByRole("figure", { name: `Contenido de «${name}»` })).toContainText("Pan");

  // Download: a signed link that answers as an attachment, never cached.
  const download = page.getByRole("link", { name: "Descargar" });
  const href = (await download.getAttribute("href")) as string;
  expect(href).toMatch(new RegExp(`^/api/files/${id}/content/[^/?]+$`));
  const answer = await page.request.get(href);
  expect(answer.status()).toBe(200);
  expect(answer.headers()["content-disposition"]).toContain("attachment");
  expect(answer.headers()["cache-control"]).toBe("private, no-store");
  expect(answer.headers()["x-content-type-options"]).toBe("nosniff");
  expect(await answer.text()).toBe("Pan\nLeche\n");
  // The link is for this file only: another id in the path is refused.
  const other = href.replace(id, "0190f5a0-0000-7000-8000-000000000000");
  expect((await page.request.get(other)).status()).toBe(404);

  // List
  await page.getByRole("navigation", { name: "Ruta" }).getByRole("link", { name: "Archivos" }).click();
  await expect(page.getByRole("link", { name: new RegExp(name) })).toContainText("Texto");

  // Replace with an image: the name, type and preview follow.
  await page.getByRole("link", { name: new RegExp(name) }).click();
  await page.getByRole("link", { name: "Sustituir" }).click();
  await expect(page.getByRole("heading", { level: 1, name: `Sustituir «${name}»` })).toBeVisible();
  const image = `${unique("punto")}.png`;
  await page
    .getByLabel("Arrastra un archivo aquí")
    .setInputFiles({ name: image, mimeType: "image/png", buffer: PNG });
  await page.getByRole("button", { name: "Sustituir el archivo" }).click();

  await expect(page).toHaveURL(new RegExp(`/app/files/${id}$`));
  await expect(page.getByRole("heading", { level: 1, name: image })).toBeVisible();
  await expect(page.getByRole("status").filter({ hasText: "He sustituido" })).toBeVisible();
  await expect(page.getByRole("img", { name: `Vista previa de «${image}»` })).toBeVisible();
  // The old link no longer gives the old bytes.
  expect(await (await page.request.get(href)).text()).not.toBe("Pan\nLeche\n");

  const results = await new AxeBuilder({ page })
    .withTags(["wcag2a", "wcag2aa", "wcag21aa", "wcag22aa"])
    .analyze();
  expect(results.violations.map((v) => v.id)).toEqual([]);

  // Delete: the dialog names the file; afterwards it is gone, links included.
  await page.getByRole("button", { name: "Borrar" }).click();
  const dialog = page.getByRole("dialog", { name: `¿Borrar «${image}»?` });
  await dialog.getByRole("button", { name: "Borrar" }).click();
  await expect(page).toHaveURL(/\/app\/files$/);
  await expect(page.getByRole("status").filter({ hasText: "He borrado" })).toHaveText(
    `He borrado «${image}».`,
  );
  await expect(page.getByRole("link", { name: new RegExp(image) })).toHaveCount(0);
  expect((await page.request.get(href)).status()).toBe(404);
});

test("a file over the limit or empty is refused before it is sent", async ({ page }) => {
  await signIn(page, "/app/files/new");
  const input = page.getByLabel("Arrastra un archivo aquí");

  await input.setInputFiles({
    name: "grande.bin",
    mimeType: "application/octet-stream",
    buffer: Buffer.alloc(10 * 1024 * 1024 + 1),
  });
  await expect(page.getByText(/el máximo son 10 MB/)).toBeVisible();
  await input.setInputFiles({ name: "vacio.txt", mimeType: "text/plain", buffer: Buffer.alloc(0) });
  await expect(page.getByText("Este archivo está vacío.")).toBeVisible();
  await page.getByRole("button", { name: "Subir el archivo" }).click();
  await expect(page).toHaveURL(/\/app\/files\/new$/);
});

test("a file that does not exist is not found, inside the shell", async ({ page }) => {
  await signIn(page, "/app/files/0190f5a0-0000-7000-8000-000000000000");
  await expect(page.getByRole("heading", { level: 1, name: "No encuentro ese archivo" })).toBeVisible();
  await expect(page.getByRole("link", { name: "Ver los archivos" })).toBeVisible();
});
