/**
 * Who is logged in, and the tokens that prove it. Plain TypeScript, no
 * React: the API client and the router both use it.
 *
 * What the backend decides (hub-backend, project-setup.md, Authentication):
 * - Login is OAuth 2.0 at POST /oauth/token: the password grant, then the
 *   refresh_token grant. Bearer tokens only, no cookies.
 * - Access tokens are short (10 minutes). Refresh tokens ROTATE: each works
 *   once, and presenting a used one is treated as theft and ends every
 *   session that descends from that login.
 *
 * What follows for a browser:
 * - Tokens live in localStorage, shared by every tab. A script injected into
 *   the page could read them; the server's Content-Security-Policy is what
 *   keeps injected scripts from running. Never weaken that policy to make a
 *   library work.
 * - Two refreshes must never run with the same refresh token, or the second
 *   one logs the person out everywhere. Tabs cannot see each other's
 *   promises, so refreshing happens inside a Web Lock that all tabs share,
 *   and the first thing done inside it is to look whether another tab has
 *   already refreshed.
 */
import { ApiError, networkError } from "./errors";

export interface Tokens {
  accessToken: string;
  refreshToken: string;
  /** Epoch milliseconds on this device's clock. */
  expiresAt: number;
  /** How long the access token was issued for, in milliseconds. */
  lifetime: number;
}

export interface SessionUser {
  id: string;
  roles: string[];
}

export type SessionState = { status: "anonymous" } | { status: "authenticated"; user: SessionUser };

/** Why the last session ended, for the login screen to explain. */
export type EndReason = "logout" | "expired" | null;

export interface SessionDeps {
  storage: Pick<Storage, "getItem" | "setItem" | "removeItem">;
  fetch: typeof fetch;
  /** `navigator.locks`. Without it only this tab is coordinated. */
  locks: Pick<LockManager, "request"> | undefined;
  now: () => number;
  tokenUrl: string;
  /** RFC 7009 revocation endpoint (`/oauth/revoke`): signing out ends the login on the server too. */
  revokeUrl: string;
  storageKey: string;
}

export interface Session {
  getState(): SessionState;
  subscribe(listener: () => void): () => void;
  endReason(): EndReason;
  login(email: string, password: string): Promise<void>;
  /**
   * Sign out: the tokens are forgotten in every tab at once, then the server
   * is asked to revoke the refresh token. That request is best effort: it
   * never throws, and a failure (no connection, an old server without the
   * endpoint) does not keep anybody signed in on this device.
   */
  logout(): Promise<void>;
  /** A token good for a request right now, refreshed first if needed. `null`: nobody is logged in. */
  accessToken(): Promise<string | null>;
  /** Replace a token the API just rejected. `null`: the session is over. */
  refresh(rejected?: string): Promise<string | null>;
  /** Call when another tab changed the storage (the `storage` event). */
  syncFromStorage(): void;
}

const ANONYMOUS: SessionState = { status: "anonymous" };
const FORM = { "content-type": "application/x-www-form-urlencoded" };

export function createSession(deps: SessionDeps): Session {
  const listeners = new Set<() => void>();
  let cachedRaw: string | null | undefined;
  let cachedState: SessionState = ANONYMOUS;
  let reason: EndReason = null;
  let queue: Promise<unknown> = Promise.resolve();

  function read(): Tokens | null {
    const raw = deps.storage.getItem(deps.storageKey);
    if (!raw) return null;
    try {
      const value = JSON.parse(raw) as Partial<Tokens>;
      if (
        typeof value.accessToken === "string" &&
        typeof value.refreshToken === "string" &&
        typeof value.expiresAt === "number" &&
        typeof value.lifetime === "number"
      ) {
        return value as Tokens;
      }
    } catch {
      // Not ours, or damaged: the same as no session.
    }
    return null;
  }

  function write(tokens: Tokens | null, why: EndReason = null) {
    if (tokens) {
      deps.storage.setItem(deps.storageKey, JSON.stringify(tokens));
    } else {
      deps.storage.removeItem(deps.storageKey);
      reason = why;
    }
    notify();
  }

  function notify() {
    for (const listener of listeners) listener();
  }

  /** Enough life left to send a request and have it arrive. */
  function isFresh(tokens: Tokens): boolean {
    return tokens.expiresAt - deps.now() > Math.min(30_000, tokens.lifetime * 0.2);
  }

  function fromResponse(body: unknown): Tokens {
    const b = body as { access_token: string; refresh_token: string; expires_in: number };
    const lifetime = b.expires_in * 1000;
    return {
      accessToken: b.access_token,
      refreshToken: b.refresh_token,
      lifetime,
      expiresAt: deps.now() + lifetime,
    };
  }

  async function tokenRequest(form: Record<string, string>): Promise<Response> {
    try {
      return await deps.fetch(deps.tokenUrl, {
        method: "POST",
        headers: FORM,
        body: new URLSearchParams(form),
      });
    } catch {
      throw networkError();
    }
  }

  /** Run `task` while no other tab (or call in this tab) is refreshing. */
  function exclusive<T>(task: () => Promise<T>): Promise<T> {
    if (deps.locks) {
      return deps.locks.request(`${deps.storageKey}.refresh`, task) as Promise<T>;
    }
    const run = queue.then(task, task);
    queue = run.catch(() => undefined);
    return run;
  }

  return {
    getState() {
      const raw = deps.storage.getItem(deps.storageKey);
      if (raw !== cachedRaw) {
        cachedRaw = raw;
        const tokens = read();
        const user = tokens ? userFrom(tokens.accessToken) : null;
        cachedState = user ? { status: "authenticated", user } : ANONYMOUS;
      }
      return cachedState;
    },

    subscribe(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },

    endReason: () => reason,

    async login(email, password) {
      const response = await tokenRequest({ grant_type: "password", username: email, password });
      if (response.ok) {
        reason = null;
        write(fromResponse(await response.json()));
        return;
      }
      // The token endpoint answers in the OAuth format, not the hub's.
      const retryAfter = Number(response.headers.get("retry-after")) || undefined;
      if (response.status === 429) throw new ApiError(429, "rate-limited", {}, retryAfter);
      if (response.status === 400) throw new ApiError(400, "invalid-credentials");
      throw new ApiError(response.status, "unknown");
    },

    async logout() {
      const tokens = read();
      // Locally first: the person asked to leave, and other tabs must follow
      // now, not after a network round trip that may never end.
      write(null, "logout");
      if (!tokens) return;
      try {
        await deps.fetch(deps.revokeUrl, {
          method: "POST",
          headers: FORM,
          body: new URLSearchParams({ token: tokens.refreshToken, token_type_hint: "refresh_token" }),
          // Finish even if the page goes away meanwhile.
          keepalive: true,
        });
      } catch {
        // Offline: the refresh token stays valid on the server until it
        // expires, but nothing on this device can use it any more.
      }
    },

    async accessToken() {
      const tokens = read();
      if (!tokens) return null;
      return isFresh(tokens) ? tokens.accessToken : this.refresh(tokens.accessToken);
    },

    refresh(rejected) {
      return exclusive(async () => {
        // Read again INSIDE the lock: while this call waited, another tab
        // may have refreshed, and its new refresh token is the only valid one.
        const current = read();
        if (!current) return null;
        if (current.accessToken !== rejected && isFresh(current)) return current.accessToken;

        const response = await tokenRequest({
          grant_type: "refresh_token",
          refresh_token: current.refreshToken,
        });
        if (response.ok) {
          const next = fromResponse(await response.json());
          write(next);
          return next.accessToken;
        }
        if (response.status === 400 || response.status === 401) {
          // The refresh token is spent, revoked or expired: the session is over.
          write(null, "expired");
          return null;
        }
        // 429 or a server error says nothing about the session. Keep it.
        throw new ApiError(response.status, response.status === 429 ? "rate-limited" : "unknown");
      });
    },

    syncFromStorage() {
      notify();
    },
  };
}

/**
 * The user as the access token describes them. This is for showing and
 * hiding things only: the token is not verified here, and the API checks
 * every request whatever the screen shows.
 */
function userFrom(accessToken: string): SessionUser | null {
  try {
    const payload = accessToken.split(".")[1] ?? "";
    const json = atob(payload.replace(/-/g, "+").replace(/_/g, "/"));
    const claims = JSON.parse(json) as { sub?: unknown; roles?: unknown };
    if (typeof claims.sub !== "string") return null;
    const roles = Array.isArray(claims.roles) ? claims.roles.filter((r) => typeof r === "string") : [];
    return { id: claims.sub, roles };
  } catch {
    return null;
  }
}
