import { expect, test } from "vitest";
import { formatBytes, formatDateTime, formatMoney } from "./format";
import { initials } from "./initials";
import { safeNext } from "./safe-next";
import { isUuid, uuidv7 } from "./uuid";

test("safeNext keeps paths inside the app", () => {
  expect(safeNext("/bookings")).toBe("/bookings");
  expect(safeNext("/bookings/42?tab=a#top")).toBe("/bookings/42?tab=a#top");
});

test("safeNext refuses everything else", () => {
  for (const hostile of [
    "//evil.example",
    "//evil.example/path",
    "https://evil.example",
    "/\\evil.example",
    "javascript:alert(1)",
    "bookings",
    "/login",
    "/login?next=/login",
    "",
    undefined,
    42,
  ]) {
    expect(safeNext(hostile), String(hostile)).toBe("/");
  }
});

test("safeNext falls back to where the caller says", () => {
  expect(safeNext("//evil.example", "/app")).toBe("/app");
  expect(safeNext(undefined, "/app")).toBe("/app");
  expect(safeNext("/app/notes", "/app")).toBe("/app/notes");
});

test("uuidv7 carries the time first, then the version and variant", () => {
  const id = uuidv7(0x0190_1234_5678, (bytes) => bytes.fill(0xff));
  expect(id).toBe("01901234-5678-7fff-bfff-ffffffffffff");
  expect(isUuid(id)).toBe(true);
  expect(isUuid(uuidv7())).toBe(true);
  // Later ids sort after earlier ones.
  expect(uuidv7(2_000_000_000_000) > uuidv7(1_000_000_000_000)).toBe(true);
  expect(isUuid("not-a-uuid")).toBe(false);
});

test("initials come from the part of the email before the @", () => {
  expect(initials("ana.garcia@example.es")).toBe("AG");
  expect(initials("admin@starter.local")).toBe("A");
  expect(initials("maría-josé_ruiz@x.es")).toBe("MJ");
  expect(initials("")).toBe("");
});

test("money arrives as minor units and is formatted for the reader", () => {
  expect(formatMoney(123456, "EUR", "es").replace(/\s/g, " ")).toBe("1234,56 €");
  expect(formatMoney(123456, "EUR", "en")).toBe("€1,234.56");
  expect(formatMoney(500, "JPY", "en")).toBe("¥500");
});

test("timestamps arrive in UTC and are shown in the reader's zone", () => {
  const options = { dateStyle: "short", timeStyle: "short", timeZone: "Europe/Madrid" } as const;
  // 09:05 UTC is 10:05 in Madrid in winter.
  expect(formatDateTime("2026-11-30T09:05:00Z", "es", options)).toBe("30/11/26, 10:05");
  expect(formatDateTime("2026-11-30T23:30:00Z", "es", options)).toBe("1/12/26, 0:30");
});

test("formatBytes counts in steps of 1024, so the 10 MB limit reads as 10 MB", () => {
  expect(formatBytes(512, "en")).toBe("512 byte");
  expect(formatBytes(1536, "en")).toBe("1.5 kB");
  expect(formatBytes(10 * 1024 * 1024, "en")).toBe("10 MB");
  expect(formatBytes(10 * 1024 * 1024, "es")).toBe("10 MB");
});
