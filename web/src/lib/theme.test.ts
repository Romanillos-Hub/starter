import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { act, renderHook } from "@testing-library/react";
import { afterEach, expect, test } from "vitest";
import { getTheme, setTheme, THEME_STORAGE_KEY, useTheme } from "./theme";

const html = document.documentElement;
afterEach(() => delete html.dataset.theme);

test("light and dark force the scheme; system leaves it to the media query", () => {
  setTheme("dark");
  expect(html.dataset.theme).toBe("dark");
  expect(localStorage.getItem(THEME_STORAGE_KEY)).toBe("dark");

  setTheme("system");
  expect(html.dataset.theme).toBeUndefined();
  expect(localStorage.getItem(THEME_STORAGE_KEY)).toBeNull();
  expect(getTheme()).toBe("system");
});

test("a damaged value is the system's choice", () => {
  localStorage.setItem(THEME_STORAGE_KEY, "purple");
  expect(getTheme()).toBe("system");
});

test("the hook follows a change made in another tab", () => {
  const { result } = renderHook(() => useTheme());
  expect(result.current).toBe("system");
  act(() => {
    localStorage.setItem(THEME_STORAGE_KEY, "light");
    window.dispatchEvent(new StorageEvent("storage", { key: THEME_STORAGE_KEY }));
  });
  expect(result.current).toBe("light");
  expect(html.dataset.theme).toBe("light");
});

// public/theme.js runs before the app, outside the bundle: it must read the
// same key and accept the same values, or the first paint and the app disagree.
test("the before-first-paint script applies what this module stored", () => {
  const script = readFileSync(resolve(import.meta.dirname, "../../public/theme.js"), "utf8");
  expect(script).toContain(`"${THEME_STORAGE_KEY}"`);
  for (const choice of ["dark", "light"] as const) {
    setTheme(choice);
    delete html.dataset.theme;
    new Function(script)();
    expect(html.dataset.theme).toBe(choice);
  }
  setTheme("system");
  new Function(script)();
  expect(html.dataset.theme).toBeUndefined();
});
