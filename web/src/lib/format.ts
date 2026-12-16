/**
 * The API sends data, never prose (hub-backend, i18n.md): timestamps in UTC
 * as RFC 3339, money as integer minor units plus an ISO 4217 code. Turning
 * them into text for a person, in their language and time zone, happens here.
 */
export function formatDateTime(iso: string, locale: string, options?: Intl.DateTimeFormatOptions): string {
  return new Intl.DateTimeFormat(locale, options ?? { dateStyle: "medium", timeStyle: "short" }).format(
    new Date(iso),
  );
}

export function formatMoney(minorUnits: number, currency: string, locale: string): string {
  const format = new Intl.NumberFormat(locale, { style: "currency", currency });
  const digits = format.resolvedOptions().maximumFractionDigits ?? 2;
  return format.format(minorUnits / 10 ** digits);
}

/**
 * A size for a person: "512 byte", "1,5 kB", "10 MB". Steps of 1024, like the
 * upload limit (10 MB is 10 485 760 bytes), so a file "of 10 MB" fits.
 */
export function formatBytes(bytes: number, locale: string): string {
  const units = ["byte", "kilobyte", "megabyte", "gigabyte"] as const;
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return new Intl.NumberFormat(locale, {
    style: "unit",
    unit: units[unit],
    unitDisplay: "short",
    maximumFractionDigits: unit === 0 ? 0 : 1,
  }).format(value);
}

/** A moment as `<input type="datetime-local">` holds it: the person's own clock, no zone. */
export function toLocalInput(iso: string): string {
  const at = new Date(iso);
  return new Date(at.getTime() - at.getTimezoneOffset() * 60_000).toISOString().slice(0, 16);
}

/** And back: the moment that clock means here, in UTC. */
export function fromLocalInput(value: string): string {
  return new Date(value).toISOString();
}
