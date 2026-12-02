/**
 * Light, dark, or whatever the system says. The brand's colours are
 * light-dark() pairs, so a forced scheme is `data-theme` on <html>
 * (tokens.css, or the generated theme, maps it to `color-scheme`); "system"
 * is no attribute, and the media query decides.
 *
 * The choice is remembered in this browser (`localStorage`, `hub.theme`),
 * applied before the first paint by public/theme.js, and followed by every
 * open tab.
 */
import { useSyncExternalStore } from "react";

export const THEMES = ["light", "dark", "system"] as const;
export type Theme = (typeof THEMES)[number];
export const THEME_STORAGE_KEY = "hub.theme";

const listeners = new Set<() => void>();

function stored(): Theme {
  try {
    const value = window.localStorage.getItem(THEME_STORAGE_KEY);
    return value === "light" || value === "dark" ? value : "system";
  } catch {
    return "system";
  }
}

function apply(theme: Theme) {
  if (theme === "system") delete document.documentElement.dataset.theme;
  else document.documentElement.dataset.theme = theme;
}

export function getTheme(): Theme {
  return stored();
}

export function setTheme(theme: Theme) {
  try {
    if (theme === "system") window.localStorage.removeItem(THEME_STORAGE_KEY);
    else window.localStorage.setItem(THEME_STORAGE_KEY, theme);
  } catch {
    // Storage blocked: the choice lasts until the page is closed.
  }
  apply(theme);
  for (const listener of listeners) listener();
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/** The current choice, re-rendering when it changes here or in another tab. */
export function useTheme(): Theme {
  return useSyncExternalStore(subscribe, getTheme, () => "system");
}

// Another tab changed it.
if (typeof window !== "undefined") {
  window.addEventListener("storage", (event) => {
    if (event.key !== null && event.key !== THEME_STORAGE_KEY) return;
    apply(stored());
    for (const listener of listeners) listener();
  });
}
