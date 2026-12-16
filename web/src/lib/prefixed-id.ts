/**
 * Ids as the API writes them: `note_2HtQUwPKVvfDfZquL3oTVM`. The prefix says
 * what the id names; the rest is a UUID in the 22 characters of the Python
 * `shortuuid` package. The server's side is `crates/common/src/prefixed_id.rs`.
 */

/** `shortuuid`'s alphabet, in ASCII order: no `0`, `1`, `I`, `O` or `l`. */
const ALPHABET = "23456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
const LENGTH = 22;

/** The prefix of each entity this app makes or reads ids of. */
export type IdPrefix = "note" | "file" | "org" | "mbr" | "act" | "sgn";

/**
 * A new id. In hub APIs the client chooses the id of what it creates, so a
 * repeated request cannot make it twice. It is a UUID version 7 (RFC 9562): 48 bits of
 * Unix time in milliseconds, then random bits, so ids sort by creation time,
 * which keeps database indexes compact.
 */
export function newId(
  prefix: IdPrefix,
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
  return `${prefix}_${shortUuid(bytes)}`;
}

/** The 16 bytes of a UUID as `shortuuid` writes them. */
export function shortUuid(bytes: Uint8Array): string {
  const base = BigInt(ALPHABET.length);
  let rest = bytes.reduce((number, byte) => (number << 8n) | BigInt(byte), 0n);
  let text = "";
  for (let i = 0; i < LENGTH; i++) {
    text = ALPHABET.charAt(Number(rest % base)) + text;
    rest /= base;
  }
  return text;
}

function fill(bytes: Uint8Array<ArrayBuffer>) {
  crypto.getRandomValues(bytes);
}

/** Whether a value (from a URL, say) is shaped like an id of that entity. */
export function isId(prefix: IdPrefix, value: string): boolean {
  const short = value.slice(prefix.length + 1);
  return (
    value.startsWith(`${prefix}_`) &&
    short.length === LENGTH &&
    [...short].every((letter) => ALPHABET.includes(letter))
  );
}
