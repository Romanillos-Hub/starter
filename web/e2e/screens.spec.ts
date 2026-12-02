import { expect, signIn, test, writeNote } from "./fixtures";

// Screenshots to look at, not to compare: `SCREENS_DIR=/some/dir pnpm e2e screens`.
// Skipped in a normal run.
const dir = process.env.SCREENS_DIR;

for (const scheme of ["light", "dark"] as const) {
  for (const [device, viewport] of [
    ["desktop", { width: 1280, height: 800 }],
    ["phone", { width: 390, height: 844 }],
  ] as const) {
    test.describe(`${scheme} ${device}`, () => {
      test.skip(!dir, "set SCREENS_DIR to take screenshots");
      test.use({ colorScheme: scheme, viewport });

      test("landing, notes list and note", async ({ page }) => {
        const shot = (name: string) =>
          page.screenshot({ path: `${dir}/${name}-${scheme}-${device}.png`, fullPage: true });
        await page.goto("/");
        await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
        await page.evaluate(() => document.fonts.ready);
        await shot("landing");

        await signIn(page);
        await writeNote(
          page,
          "Ideas para el huerto",
          "Tomates en marzo.\nRegar al atardecer.\n\nPreguntar a Rosa por las semillas de calabaza.",
        );
        await page.goto("/app/notes");
        await expect(page.getByRole("link", { name: /Ideas para el huerto/ }).first()).toBeVisible();
        await shot("notes");

        await page
          .getByRole("link", { name: /Ideas para el huerto/ })
          .first()
          .click();
        await expect(page.getByRole("heading", { level: 1, name: "Ideas para el huerto" })).toBeVisible();
        await shot("note");
      });
    });
  }
}
