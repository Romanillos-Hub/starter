/**
 * The frontend translates; the API does not (hub-backend, i18n.md).
 *
 * One JSON catalogue per language in this folder, written in ICU
 * MessageFormat so plurals and inserted values work in every language.
 * The copy follows the brand's writing rules (brand/brand.md): the product
 * speaks in the first person singular, informally, with gender-free words.
 *
 * `pnpm check:i18n` fails when a language lacks a key, when two languages
 * disagree on a message's values, or when an error slug declared in
 * api/openapi/ has no translation.
 */
import i18n from "i18next";
import ICU from "i18next-icu";
import { initReactI18next } from "react-i18next";
import { isApiError, type Problem } from "@/api/errors";
import en from "./en.json";
import es from "./es.json";

export const LOCALES = ["es", "en"] as const;
export type Locale = (typeof LOCALES)[number];
/** The project's default language, from its brand. Also the fallback for a missing key. */
export const DEFAULT_LOCALE: Locale = "es";
const STORAGE_KEY = "hub.locale";
// kind:site:begin
// The public site speaks the project's language, and the app does too until
// the person picks another (or the site's link says ?lang=): moving between
// them never flips the language. An app-only project follows the browser.
const FOLLOW_BROWSER: boolean = false;
// kind:site:end
// kind:app:enable const FOLLOW_BROWSER: boolean = true;

declare module "i18next" {
  interface CustomTypeOptions {
    resources: { translation: typeof es };
  }
}

/** A language this app has, from a tag like `es`, `es-MX` or `EN`. */
export function knownLocale(tag: string | null | undefined): Locale | undefined {
  return LOCALES.find((locale) => locale === tag?.toLowerCase().split("-")[0]);
}

/**
 * The person's own choice first, then (if `followBrowser`) the browser's
 * languages in order, then the default.
 */
export function pickLocale(
  stored: string | null,
  preferred: readonly string[],
  followBrowser = true,
): Locale {
  const fromBrowser = followBrowser
    ? preferred.map(knownLocale).find((locale) => locale !== undefined)
    : undefined;
  return knownLocale(stored) ?? fromBrowser ?? DEFAULT_LOCALE;
}

/**
 * `?lang=es` in the address (the public site's "Entrar" sends it) is a choice
 * like the user menu's: it is saved, and taken out of the address so a shared
 * link does not carry it.
 */
function takeLocaleFromAddress() {
  const url = new URL(window.location.href);
  const locale = knownLocale(url.searchParams.get("lang"));
  if (!url.searchParams.has("lang")) return;
  if (locale) window.localStorage.setItem(STORAGE_KEY, locale);
  url.searchParams.delete("lang");
  window.history.replaceState(window.history.state, "", url.pathname + url.search + url.hash);
}

export function setLocale(locale: Locale) {
  window.localStorage.setItem(STORAGE_KEY, locale);
  void i18n.changeLanguage(locale);
}

takeLocaleFromAddress();

void i18n
  .use(ICU)
  .use(initReactI18next)
  .init({
    resources: { es: { translation: es }, en: { translation: en } },
    lng: pickLocale(window.localStorage.getItem(STORAGE_KEY), navigator.languages, FOLLOW_BROWSER),
    fallbackLng: DEFAULT_LOCALE,
    interpolation: { escapeValue: false },
  });

document.documentElement.lang = i18n.language;
i18n.on("languageChanged", (locale) => {
  document.documentElement.lang = locale;
});

/**
 * The sentence to show for a failure. An `ApiError` is translated by its
 * slug and filled with its params; anything else, or a slug this version of
 * the app has no text for, gets the generic sentence. `title` from the API
 * is never shown.
 *
 * `defaults` fills values the sentence needs when the API did not send them
 * (the limits a form already knows); the API's own `params` always win.
 */
export function errorMessage(error: unknown, defaults: Record<string, unknown> = {}): string {
  if (!isApiError(error)) return i18n.t("errors.unknown");
  return problemMessage(error, { seconds: error.retryAfterSeconds ?? 60, ...defaults });
}

/** The same for one of an `ApiError`'s `problems`: a form shows each under its field. */
export function problemMessage(problem: Problem, defaults: Record<string, unknown> = {}): string {
  const key = `errors.${problem.slug}`;
  if (!i18n.exists(key)) return i18n.t("errors.unknown");
  return String(i18n.t(key as "errors.unknown", { ...defaults, ...problem.params } as never));
}

export default i18n;
