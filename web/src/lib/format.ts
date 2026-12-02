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
