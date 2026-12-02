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
import { isApiError } from "@/api/errors";
import en from "./en.json";
import es from "./es.json";

export const LOCALES = ["es", "en"] as const;
export type Locale = (typeof LOCALES)[number];
/** The project's default language, from its brand. Also the fallback for a missing key. */
export const DEFAULT_LOCALE: Locale = "es";
const STORAGE_KEY = "hub.locale";

declare module "i18next" {
  interface CustomTypeOptions {
    resources: { translation: typeof es };
  }
}

/** The person's own choice first, then the browser's languages in order, then the default. */
export function pickLocale(stored: string | null, preferred: readonly string[]): Locale {
  const known = (tag: string | null | undefined) =>
    LOCALES.find((locale) => locale === tag?.toLowerCase().split("-")[0]);
  return known(stored) ?? preferred.map(known).find((locale) => locale !== undefined) ?? DEFAULT_LOCALE;
}

export function setLocale(locale: Locale) {
  window.localStorage.setItem(STORAGE_KEY, locale);
  void i18n.changeLanguage(locale);
}

void i18n
  .use(ICU)
  .use(initReactI18next)
  .init({
    resources: { es: { translation: es }, en: { translation: en } },
    lng: pickLocale(window.localStorage.getItem(STORAGE_KEY), navigator.languages),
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
 * the app has no text for, gets the generic sentence. `message` from the API
 * is never shown.
 *
 * `defaults` fills values the sentence needs when the API did not send them
 * (the limits a form already knows); the API's own `params` always win.
 */
export function errorMessage(error: unknown, defaults: Record<string, unknown> = {}): string {
  if (isApiError(error)) {
    const key = `errors.${error.slug}`;
    if (i18n.exists(key)) {
      const values = { seconds: error.retryAfterSeconds ?? 60, ...defaults, ...error.params };
      return String(i18n.t(key as "errors.unknown", values as never));
    }
  }
  return i18n.t("errors.unknown");
}

export default i18n;
