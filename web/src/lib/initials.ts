/**
 * Up to two letters for an avatar, from an email address: "ana.garcia@x.es"
 * gives "AG", "admin@x" gives "A". Only the part before the @ is used.
 */
export function initials(email: string): string {
  const local = email.split("@")[0] ?? "";
  const parts = local.split(/[._+-]+/).filter(Boolean);
  const letters = parts.slice(0, 2).map((part) => [...part][0] ?? "");
  return letters.join("").toLocaleUpperCase();
}
