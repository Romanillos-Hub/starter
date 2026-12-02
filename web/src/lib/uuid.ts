/**
 * A UUID version 7 (RFC 9562): 48 bits of Unix time in milliseconds, then
 * random bits. Hub commands take ids chosen by the client (the backend's
 * "commands return nothing"), and v7 ids sort by creation time, which keeps
 * database indexes compact.
 */
export function uuidv7(
  now: number = Date.now(),
  random: (bytes: Uint8Array<ArrayBuffer>) => void = fill,
): string {
  const bytes = new Uint8Array(16);
  random(bytes);
  // 48-bit big-endian timestamp.
  let time = now;
  for (let i = 5; i >= 0; i--) {
    bytes[i] = time % 256;
    time = Math.floor(time / 256);
  }
  bytes[6] = 0x70 | ((bytes[6] ?? 0) & 0x0f); // version 7
  bytes[8] = 0x80 | ((bytes[8] ?? 0) & 0x3f); // variant 10
  const hex = [...bytes].map((b) => b.toString(16).padStart(2, "0")).join("");
  return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
}

function fill(bytes: Uint8Array<ArrayBuffer>) {
  crypto.getRandomValues(bytes);
}

const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

/** Whether a value (from a URL, say) is shaped like a UUID at all. */
export function isUuid(value: string): boolean {
  return UUID.test(value);
}
