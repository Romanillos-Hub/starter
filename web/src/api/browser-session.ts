import { createSession } from "./session";

const STORAGE_KEY = "hub.session";

/** The session of this browser: tokens in localStorage, refresh coordinated across tabs. */
export const session = createSession({
  storage: window.localStorage,
  fetch: (input, init) => window.fetch(input, init),
  locks: navigator.locks,
  now: () => Date.now(),
  tokenUrl: "/oauth/token",
  revokeUrl: "/oauth/revoke",
  storageKey: STORAGE_KEY,
});

// Another tab logged in, refreshed or logged out.
window.addEventListener("storage", (event) => {
  if (event.key === null || event.key === STORAGE_KEY) session.syncFromStorage();
});
