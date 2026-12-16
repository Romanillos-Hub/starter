import type { Page } from "@playwright/test";
import { ADMIN, expect, planActivity, registerOrganization, signIn, test, unique } from "./fixtures";

const rows = (page: Page, list: string) => page.getByRole("region", { name: list }).getByRole("listitem");

test("register an organization, rename it, and only people with an account join", async ({ page }) => {
  await signIn(page);
  const name = unique("Vecinas");
  const id = await registerOrganization(page, name);
  expect(id).toMatch(/^org_[2-9A-HJ-NP-Za-km-z]{22}$/);
  await expect(page.getByRole("status").filter({ hasText: "He registrado" })).toHaveText(
    `He registrado «${name}».`,
  );

  await page.getByRole("link", { name: "Cambiar el nombre" }).click();
  await page.getByLabel("Nombre").fill("");
  await page.getByRole("button", { name: "Guardar el nombre" }).click();
  await expect(page.getByText("Escribe un nombre.")).toBeVisible();
  const renamed = `${name} de Romanillos`;
  await page.getByLabel("Nombre").fill(renamed);
  await page.getByRole("button", { name: "Guardar el nombre" }).click();
  await expect(page.getByRole("heading", { level: 1, name: renamed })).toBeVisible();

  await page.getByRole("link", { name: "Miembros" }).click();
  await expect(rows(page, "Miembros")).toContainText([`${ADMIN.email}`]);
  const add = page.getByRole("form", { name: "Añadir a alguien" });
  for (const [email, refusal] of [
    ["nadie@example.org", "No hay nadie con ese correo."],
    [ADMIN.email, "Ya está en la organización."],
  ] as const) {
    await add.getByLabel("Correo electrónico").fill(email);
    await add.getByRole("button", { name: "Añadir" }).click();
    await expect(add.getByRole("alert")).toContainText(refusal);
  }

  // The only manager can neither step down nor leave.
  const needed = "La organización necesita una gestora.";
  await page.getByRole("button", { name: "Quitar de gestora" }).click();
  await expect(rows(page, "Miembros").getByRole("alert")).toContainText(needed);
  await page.getByRole("button", { name: "Irme" }).click();
  const dialog = page.getByRole("dialog");
  await dialog.getByRole("button", { name: "Irme" }).click();
  await expect(dialog.getByRole("alert")).toContainText(needed);
});

test("plan an activity, publish it, sign up, see it in my sign-ups, and call it off", async ({ page }) => {
  await signIn(page);
  await registerOrganization(page, unique("Club"));
  const organization = page.url();
  const title = unique("Excursión");
  await planActivity(page, title, { places: 1, leader: ADMIN.email });
  await expect(page.getByText("Borrador", { exact: true })).toBeVisible();
  await expect(page.getByText("Solo la ven las gestoras.")).toBeVisible();
  await expect(page.getByRole("article")).toContainText(ADMIN.email);

  // Empty what can be empty, and the rest stays.
  await page.getByRole("link", { name: "Editar" }).click();
  await expect(page.getByLabel("Responsable")).not.toHaveValue("");
  await page.getByLabel("Responsable").selectOption("Nadie");
  await page.getByRole("button", { name: "Guardar los cambios" }).click();
  await expect(page.getByRole("status").filter({ hasText: "He guardado los cambios" })).toBeVisible();
  await expect(page.getByRole("article")).toContainText("Nadie");

  await page.getByRole("button", { name: "Publicar" }).click();
  await expect(page.getByText("Publicada", { exact: true })).toBeVisible();

  const panel = page.getByRole("region", { name: "Plazas" });
  await expect(panel).toContainText("0 de 1 plaza ocupada");
  await panel.getByRole("button", { name: "Apuntarme" }).click();
  await expect(panel).toContainText("Tienes plaza.");
  await expect(panel).toContainText("1 de 1 plaza ocupada");
  await expect(rows(page, "Quién se ha apuntado")).toHaveText([ADMIN.email]);

  await page.getByRole("link", { name: "Mis inscripciones" }).click();
  const mine = rows(page, "Mis inscripciones").filter({ hasText: title });
  await expect(mine).toContainText("Tienes plaza");
  await mine.getByRole("link").click();

  await panel.getByRole("button", { name: "Borrarme" }).click();
  await expect(panel).toContainText("Quedan plazas.");
  await expect(panel).toContainText("0 de 1 plaza ocupada");

  await page.getByRole("button", { name: "Cancelar la actividad" }).click();
  const dialog = page.getByRole("dialog");
  await dialog.getByRole("button", { name: "Cancelar la actividad" }).click();
  await expect(dialog.getByRole("alert")).toHaveText("Escribe el motivo.");
  await dialog.getByLabel("Motivo").fill("Hay aviso de tormenta");
  await dialog.getByRole("button", { name: "Cancelar la actividad" }).click();
  await expect(dialog).toBeHidden();
  await expect(page.getByRole("alert")).toContainText("Hay aviso de tormenta");
  await expect(panel).toContainText("Ya no admite inscripciones.");
  await expect(page.getByRole("button", { name: "Publicar" })).toHaveCount(0);

  // The filter and the order live in the address, so they survive a reload.
  await page.goto(organization);
  await page.getByLabel("Mostrar").selectOption("Publicada");
  await expect(page.getByText("Ninguna está en ese estado.")).toBeVisible();
  await page.getByLabel("Mostrar").selectOption("Cancelada");
  await expect(rows(page, "Actividades")).toHaveCount(1);
  await page.reload();
  await expect(page.getByLabel("Mostrar")).toHaveValue("cancelled");
  await expect(rows(page, "Actividades")).toContainText([title]);
});

test("the list follows the order asked for", async ({ page }) => {
  await signIn(page);
  await registerOrganization(page, unique("Club"));
  const organization = page.url();
  for (const [title, day] of [
    ["Óperas", "12"],
    ["zumba", "10"],
    ["Ajedrez", "11"],
  ] as const) {
    await page.goto(organization);
    await planActivity(page, title, { startsAt: `2099-05-${day}T10:00` });
  }
  await page.goto(organization);
  const titles = rows(page, "Actividades").locator("span.font-medium.truncate");
  await expect(titles).toHaveText(["zumba", "Ajedrez", "Óperas"]);
  await page.getByLabel("Orden").selectOption("Título, de la A a la Z");
  await expect(titles).toHaveText(["Ajedrez", "Óperas", "zumba"]);
  await expect(page).toHaveURL(/sort=title/);
  await page.getByLabel("Orden").selectOption("La más lejana primero");
  await expect(titles).toHaveText(["Óperas", "Ajedrez", "zumba"]);
});

test("what is not there is not found inside the shell", async ({ page }) => {
  await signIn(page);
  for (const [path, heading] of [
    ["organizations/org_2HtQUwPKVvfDfZquL3oTVM", "No encuentro esa organización"],
    ["organizations/nope/members", "No encuentro esa organización"],
    ["activities/act_2HtQUwPKVvfDfZquL3oTVM", "No encuentro esa actividad"],
    ["activities/nope/edit", "No encuentro esa actividad"],
  ] as const) {
    await page.goto(`/app/${path}`);
    await expect(page.getByRole("heading", { level: 1, name: heading }), path).toBeVisible();
    await expect(page.getByRole("navigation", { name: "Navegación" })).toBeVisible();
  }
});
