import { beforeAll, expect, test } from "vitest";
import { ApiError } from "@/api/errors";
import i18n, { errorMessage, pickLocale } from "./index";

beforeAll(() => i18n.changeLanguage("es"));

test("an API error is translated by slug and filled with its params", () => {
  const error = new ApiError(400, "note-title-too-long", { max: 120 });
  expect(errorMessage(error)).toBe("El título puede tener hasta 120 caracteres.");
});

test("values the API did not send come from the caller's defaults; the API's win", () => {
  expect(errorMessage(new ApiError(400, "note-title-too-long"), { max: 120 })).toBe(
    "El título puede tener hasta 120 caracteres.",
  );
  expect(errorMessage(new ApiError(400, "note-title-too-long", { max: 80 }), { max: 120 })).toBe(
    "El título puede tener hasta 80 caracteres.",
  );
});

test("plurals follow the language", async () => {
  expect(errorMessage(new ApiError(429, "rate-limited", {}, 1))).toContain("Espera 1 segundo y");
  expect(errorMessage(new ApiError(429, "rate-limited", {}, 12))).toContain("Espera 12 segundos y");
  await i18n.changeLanguage("en");
  expect(errorMessage(new ApiError(429, "rate-limited", {}, 12))).toContain("Wait 12 seconds and");
  await i18n.changeLanguage("es");
});

test("a slug this version has no text for gets the generic sentence, never the API's message", () => {
  const future = new ApiError(409, "note-overlaps-holiday", { day: "2026-12-25" });
  expect(errorMessage(future)).toBe("Ha pasado algo que no esperaba. Prueba de nuevo.");
  expect(errorMessage(new Error("title must be at most 120 characters"))).toBe(
    "Ha pasado algo que no esperaba. Prueba de nuevo.",
  );
});

test("language: the person's choice, then the browser's order, then the default", () => {
  expect(pickLocale("en", ["es-ES"])).toBe("en");
  expect(pickLocale(null, ["fr-FR", "en-GB", "es"])).toBe("en");
  expect(pickLocale(null, ["es-MX"])).toBe("es");
  expect(pickLocale("xx", ["de", "fr"])).toBe("es");
});

test("language without following the browser: the person's choice, then the default", () => {
  expect(pickLocale(null, ["en-GB"], false)).toBe("es");
  expect(pickLocale("en", ["es"], false)).toBe("en");
});
