import { expect, test } from "vitest";
import { toRoles } from "./shadcn-roles.mjs";

test("colour names become brand roles, keeping variants and opacity", () => {
  expect(toRoles(`"bg-primary text-primary-foreground hover:bg-primary/80"`)).toBe(
    `"bg-primary text-on-primary hover:bg-primary/80"`,
  );
  expect(toRoles(`"placeholder:text-muted-foreground border-input focus-visible:ring-ring/50"`)).toBe(
    `"placeholder:text-text-muted border-border-strong focus-visible:ring-focus/50"`,
  );
  expect(toRoles(`"[&_a]:hover:text-foreground *:data-[slot=x]:text-destructive/90"`)).toBe(
    `"[&_a]:hover:text-text *:data-[slot=x]:text-danger/90"`,
  );
});

test("the quiet shadcn accent is not the brand accent", () => {
  expect(toRoles(`"focus:bg-accent focus:text-accent-foreground bg-muted"`)).toBe(
    `"focus:bg-subtle focus:text-text bg-subtle"`,
  );
});

test("dark overrides are removed: roles flip by themselves", () => {
  expect(toRoles(`"bg-transparent dark:bg-input/30 md:text-sm dark:aria-invalid:ring-destructive/40"`)).toBe(
    `"bg-transparent md:text-sm"`,
  );
});

test("raw variables, radii and shadows", () => {
  expect(toRoles(`"--normal-bg": "var(--popover)"`)).toBe(`"--normal-bg": "var(--color-surface-raised)"`);
  expect(
    toRoles(`"rounded-4xl rounded-xl rounded-t-xl shadow-lg rounded-[min(var(--radius-md),10px)]"`),
  ).toBe(`"rounded-full rounded-lg rounded-t-lg shadow-raised rounded-[min(var(--radius),10px)]"`);
});

test("words that only look like colour names are left alone", () => {
  const same = `"border border-transparent text-sm ring-3 outline-none text-center border-t"`;
  expect(toRoles(same)).toBe(same);
  expect(toRoles(`import { Label } from "@/components/ui/label"`)).toBe(`import { Label } from "@/ui/label"`);
});

test("the focus ring becomes the brand outline", () => {
  expect(
    toRoles(
      `"border outline-none focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 disabled:opacity-50"`,
    ),
  ).toBe(
    `"border focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus disabled:opacity-50"`,
  );
});

test("overlay veil and client directive", () => {
  expect(toRoles(`"use client"\n\nimport x from "y"\nconst c = "fixed bg-black/10 z-50"`)).toBe(
    `import x from "y"\nconst c = "fixed bg-scrim z-50"`,
  );
});
