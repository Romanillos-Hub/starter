import { expect, test } from "vitest";
import { formatBytes, formatDateTime, formatMoney, fromLocalInput, toLocalInput } from "./format";
import { initials } from "./initials";
import { isId, newId, shortUuid } from "./prefixed-id";
import { safeNext } from "./safe-next";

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

test("a new id is its prefix and a version 7 UUID, time first, as a shortuuid", () => {
  // 01901234-5678-7fff-bfff-ffffffffffff
  const id = newId("note", 0x0190_1234_5678, (bytes) => bytes.fill(0xff));
  expect(id).toBe("note_2HrQ9WaW2S6iTBo7PNA8o9");
  // Later ids sort after earlier ones.
  expect(newId("note", 2_000_000_000_000) > newId("note", 1_000_000_000_000)).toBe(true);
});

// Made with Python's shortuuid 1.0.13; the server checks the same ones
// (crates/common/src/prefixed_id.rs).
test.each([
  ["00000000000000000000000000000000", "2222222222222222222222"],
  ["00000000000000000000000000000001", "2222222222222222222223"],
  ["0190f5a0000070008000000000000000", "2HtQUwPKVvfDfZquL3oTVM"],
  ["3b1f8b40222c4a6eb77e779d5a94e21c", "CXc85b4rqinB7s5J52TRYb"],
  ["ffffffffffffffffffffffffffffffff", "oZEq7ovRbLq6UnGMPwc8B5"],
])("the UUID %s is written as Python's shortuuid does", (hex, short) => {
  const bytes = Uint8Array.from(hex.match(/../g) ?? [], (pair) => Number.parseInt(pair, 16));
  expect(shortUuid(bytes)).toBe(short);
});

test("isId accepts only ids of that entity", () => {
  expect(isId("note", newId("note"))).toBe(true);
  for (const wrong of [
    newId("file"),
    "not-a-note-id",
    "2HtQUwPKVvfDfZquL3oTVM",
    "note_2HtQUwPKVvfDfZquL3oTV",
    "note_0HtQUwPKVvfDfZquL3oTVM",
    "0190f5a0-0000-7000-8000-000000000000",
  ]) {
    expect(isId("note", wrong), wrong).toBe(false);
  }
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

test("a moment goes to a datetime field and back without moving", () => {
  expect(toLocalInput(fromLocalInput("2027-05-03T10:00"))).toBe("2027-05-03T10:00");
  expect(fromLocalInput(toLocalInput("2027-05-03T10:00:00Z"))).toBe("2027-05-03T10:00:00.000Z");
});
