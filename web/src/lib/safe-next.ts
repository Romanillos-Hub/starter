/**
 * Where to go after login. The value comes from the URL (`/login?next=...`),
 * so anybody can write it: only a path inside this app is accepted. Anything
 * else (another site, `//evil.example`, the login page itself) becomes
 * `fallback`.
 */
export function safeNext(next: unknown, fallback = "/"): string {
  if (typeof next !== "string") return fallback;
  if (!next.startsWith("/") || next.startsWith("//") || next.includes("\\")) return fallback;
  try {
    const url = new URL(next, "http://app.invalid");
    if (url.origin !== "http://app.invalid") return fallback;
    if (url.pathname === "/login") return fallback;
    return `${url.pathname}${url.search}${url.hash}`;
  } catch {
    return fallback;
  }
}
