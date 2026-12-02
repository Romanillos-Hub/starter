import { expect, test } from "vitest";
import { check, declaredSlugs, icuArguments } from "./check-i18n.mjs";
import { buildMark } from "./gen-marks.mjs";
import { buildTheme, themeSwitch, tokenNames } from "./gen-theme.mjs";

const spec = {
  "x-error-slugs": ["unauthenticated"],
  paths: { "/a": { post: { "x-error-slugs": ["a-invalid"] }, get: {} } },
};

test("slugs are collected from the spec root and from each operation", () => {
  expect([...declaredSlugs([spec])].sort()).toEqual(["a-invalid", "unauthenticated"]);
});

test("ICU arguments include those inside plural branches", () => {
  expect(icuArguments("{n, plural, one {# of {max}} other {# of {max}}} by {who}")).toEqual([
    "max",
    "n",
    "who",
  ]);
});

test("agreeing catalogues pass", () => {
  const es = { title: "Hola", errors: { unauthenticated: "Entra", "a-invalid": "Entre {min} y {max}" } };
  const en = { title: "Hi", errors: { unauthenticated: "Sign in", "a-invalid": "Between {min} and {max}" } };
  expect(check({ es, en }, declaredSlugs([spec]))).toEqual([]);
});

test("each kind of disagreement is reported", () => {
  const es = { title: "Hola", only: "x", errors: { unauthenticated: "Entra {n, plural, one {#}", old: "x" } };
  const en = { title: "Hi {name}", errors: { unauthenticated: "Sign in", old: "x" } };
  const problems = check({ es, en }, declaredSlugs([spec])).join("\n");
  expect(problems).toContain('en: missing "only"');
  expect(problems).toContain('"title" takes different values per language');
  expect(problems).toContain('es: "errors.unauthenticated" is not valid ICU');
  expect(problems).toContain('es: no translation for error slug "a-invalid"');
  expect(problems).toContain('"errors.old" translates a slug that no spec');
});

const tokens = `:root {
  --color-bg: light-dark(#fff, #000);
  --color-text: #111;
  --font-text: "Inter", sans-serif;
  --text-sm: 0.875rem;
  --radius: 8px;
  --radius-lg: 12px;
  --control-height: 40px;
}
[data-theme="dark"] { color-scheme: dark; }`;

test("the theme names every brand token and defines none of them", () => {
  expect(tokenNames(tokens)).toContain("--radius-lg");
  const theme = buildTheme(tokens);
  expect(theme).toContain("@theme inline reference {");
  expect(theme).toContain("--color-*: initial;");
  expect(theme).toContain("  --color-bg: var(--color-bg);");
  expect(theme).toContain("  --font-sans: var(--font-text);");
  expect(theme).toContain("  --radius-md: var(--radius);");
  expect(theme).toContain("  --spacing-control: var(--control-height);");
  // Not in these tokens, so not in the theme.
  expect(theme).not.toContain("--spacing-hit");
  expect(theme).not.toContain("light-dark(#fff");
});

test("a derived role yields to the brand once the brand defines it", () => {
  expect(buildTheme(tokens)).toMatch(/:root \{\n {2}--color-subtle: color-mix/);
  const withRole = tokens.replace("--color-text: #111;", "--color-text: #111;\n  --color-subtle: #eee;");
  expect(buildTheme(withRole)).not.toMatch(/:root \{\n {2}--color-subtle: color-mix/);
});

test("the theme switch works with any brand: a missing data-theme rule is supplied", () => {
  expect(themeSwitch(tokens)).toEqual([
    "/* The theme switch: tokens.css does not force a scheme, so the theme does. */",
    ':root[data-theme="light"] {\n  color-scheme: light;\n}',
    "",
  ]);
  const both = `${tokens}\n[data-theme="light"] { color-scheme: light; }`;
  expect(themeSwitch(both)).toEqual([]);
  expect(buildTheme(":root {\n  --color-bg: #fff;\n}")).toContain(':root[data-theme="dark"]');
});

test("the brand symbol becomes a component with no inline <style> and a themable star", () => {
  const svg = `<!-- c --><svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" fill="currentColor"><path fill-rule="evenodd" d="M1 1z"/><path style="fill: var(--rh-star, currentColor)" d="M2 2z"/></svg>`;
  const mark = buildMark(svg);
  expect(mark).toContain('viewBox="0 0 32 32"');
  expect(mark).toContain('<path d="M1 1z" fillRule="evenodd" />');
  expect(mark).toContain('style={{ fill: "var(--rh-star, currentColor)" }}');
  expect(mark).not.toContain("<style");
  expect(mark).toContain('aria-hidden="true"');
});
