import { describe, expect, test, vi } from "vitest";
import { ApiError } from "./errors";
import { createSession, type SessionDeps } from "./session";

/**
 * A stand-in for hub-backend's identity context with the behaviour that
 * matters here: refresh tokens rotate, and presenting a used one revokes
 * every token of that login.
 */
function tokenServer({ accessSeconds = 600 } = {}) {
  let serial = 0;
  let valid: string | null = null;
  const used = new Set<string>();
  const calls = { password: 0, refresh: 0, revoked: [] as string[] };
  let failWith: number | "network" | null = null;

  const jwt = () => {
    const payload = btoa(JSON.stringify({ sub: "user-1", roles: ["staff"] })).replace(/=+$/, "");
    return `header.${payload}.signature-${++serial}`;
  };
  const issue = () => {
    valid = `refresh-${++serial}`;
    return new Response(
      JSON.stringify({
        access_token: jwt(),
        refresh_token: valid,
        expires_in: accessSeconds,
        token_type: "Bearer",
      }),
    );
  };
  const refuse = () => new Response(JSON.stringify({ error: "invalid_grant" }), { status: 400 });

  const fetch = vi.fn(async (url: RequestInfo | URL, init?: RequestInit) => {
    // Let other tasks run, as a real network call would.
    await new Promise((resolve) => setTimeout(resolve, 0));
    if (failWith === "network") throw new TypeError("Failed to fetch");
    if (failWith) return new Response("busy", { status: failWith });
    const form = init?.body as URLSearchParams;
    if (String(url) === "/oauth/revoke") {
      // RFC 7009: always 200, and the whole login ends.
      const token = form.get("token") ?? "";
      calls.revoked.push(token);
      if (token === valid) valid = null;
      return new Response(null, { status: 200 });
    }
    if (form.get("grant_type") === "password") {
      calls.password += 1;
      return form.get("password") === "right" ? issue() : refuse();
    }
    calls.refresh += 1;
    const presented = form.get("refresh_token") ?? "";
    if (presented === valid) {
      used.add(presented);
      return issue();
    }
    if (used.has(presented)) valid = null; // reuse: the whole login is revoked
    return refuse();
  });
  return {
    fetch: fetch as unknown as typeof globalThis.fetch,
    calls,
    fail: (how: typeof failWith) => (failWith = how),
  };
}

function memoryStorage() {
  const items = new Map<string, string>();
  return {
    getItem: (key: string) => items.get(key) ?? null,
    setItem: (key: string, value: string) => void items.set(key, value),
    removeItem: (key: string) => void items.delete(key),
  };
}

/** What `navigator.locks` gives every tab of an origin: one holder at a time, per name. */
function sharedLocks() {
  const tails = new Map<string, Promise<unknown>>();
  return {
    request: ((name: string, task: () => Promise<unknown>) => {
      const run = (tails.get(name) ?? Promise.resolve()).then(task, task);
      tails.set(
        name,
        run.catch(() => undefined),
      );
      return run;
    }) as LockManager["request"],
  };
}

function browser(server = tokenServer(), { locks = true } = {}) {
  const clock = { now: 1_000_000 };
  const shared = {
    storage: memoryStorage(),
    fetch: server.fetch,
    now: () => clock.now,
    tokenUrl: "/oauth/token",
    revokeUrl: "/oauth/revoke",
    storageKey: "hub.session",
  };
  const lockManager = sharedLocks();
  // Each tab has its own JavaScript, and shares storage and locks.
  const tab = () =>
    createSession({ ...shared, locks: locks ? lockManager : undefined } satisfies SessionDeps);
  return { server, clock, tab, storage: shared.storage };
}

describe("login", () => {
  test("stores the tokens and exposes who the user is", async () => {
    const { tab } = browser();
    const session = tab();
    expect(session.getState()).toEqual({ status: "anonymous" });

    await session.login("ana@example.es", "right");

    expect(session.getState()).toEqual({ status: "authenticated", user: { id: "user-1", roles: ["staff"] } });
    expect(await session.accessToken()).toMatch(/^header\./);
  });

  test("a refused login is one slug, whatever was wrong", async () => {
    const { tab } = browser();
    const session = tab();
    await expect(session.login("ana@example.es", "wrong")).rejects.toMatchObject({
      slug: "invalid-credentials",
    });
    expect(session.getState().status).toBe("anonymous");
  });

  test("no connection is not a wrong password", async () => {
    const { tab, server } = browser();
    server.fail("network");
    await expect(tab().login("ana@example.es", "right")).rejects.toMatchObject({ slug: "network" });
  });

  test("a second tab sees the login", async () => {
    const { tab } = browser();
    const [one, two] = [tab(), tab()];
    await one.login("ana@example.es", "right");
    expect(two.getState().status).toBe("authenticated");
  });
});

describe("refresh", () => {
  test("a fresh token is used as it is", async () => {
    const { tab, server } = browser();
    const session = tab();
    await session.login("ana@example.es", "right");
    await session.accessToken();
    await session.accessToken();
    expect(server.calls.refresh).toBe(0);
  });

  test("a token about to expire is replaced before it is used", async () => {
    const { tab, server, clock } = browser();
    const session = tab();
    await session.login("ana@example.es", "right");
    const first = await session.accessToken();

    clock.now += 600_000 - 10_000; // 10 seconds of life left
    const second = await session.accessToken();

    expect(second).not.toBe(first);
    expect(server.calls.refresh).toBe(1);
  });

  test("many requests at once cause one refresh", async () => {
    const { tab, server, clock } = browser();
    const session = tab();
    await session.login("ana@example.es", "right");
    clock.now += 700_000;

    const tokens = await Promise.all([session.accessToken(), session.accessToken(), session.accessToken()]);

    expect(new Set(tokens).size).toBe(1);
    expect(server.calls.refresh).toBe(1);
  });

  test("two tabs refreshing at the same moment do not end the session", async () => {
    const { tab, server, clock } = browser();
    const [one, two] = [tab(), tab()];
    await one.login("ana@example.es", "right");
    clock.now += 700_000;

    const [a, b] = await Promise.all([one.accessToken(), two.accessToken()]);

    // The second tab found the first tab's new tokens inside the lock.
    expect(a).not.toBeNull();
    expect(b).toBe(a);
    expect(server.calls.refresh).toBe(1);
    expect(one.getState().status).toBe("authenticated");
    expect(two.getState().status).toBe("authenticated");
  });

  test("WITHOUT the shared lock the same moment logs everybody out (what the lock is for)", async () => {
    const { tab, server, clock } = browser(tokenServer(), { locks: false });
    const [one, two] = [tab(), tab()];
    await one.login("ana@example.es", "right");
    clock.now += 700_000;

    const results = await Promise.all([one.accessToken(), two.accessToken()]);

    // Both presented the same refresh token: the server took the second as
    // theft and revoked the login, including the token the first just got.
    expect(server.calls.refresh).toBe(2);
    expect(results).toContain(null);
    clock.now += 700_000;
    expect(await one.accessToken()).toBeNull();
    expect(await two.accessToken()).toBeNull();
  });

  test("a token the API rejected is replaced even if the clock says it is fresh", async () => {
    const { tab, server } = browser();
    const session = tab();
    await session.login("ana@example.es", "right");
    const rejected = (await session.accessToken()) as string;

    const replacement = await session.refresh(rejected);

    expect(replacement).not.toBe(rejected);
    expect(server.calls.refresh).toBe(1);
    // A second request rejected with the same old token reuses the replacement.
    expect(await session.refresh(rejected)).toBe(replacement);
    expect(server.calls.refresh).toBe(1);
  });

  test("a refused refresh ends the session and says why", async () => {
    const { tab, clock, storage } = browser();
    const session = tab();
    await session.login("ana@example.es", "right");
    const stored = JSON.parse(storage.getItem("hub.session") as string);
    storage.setItem("hub.session", JSON.stringify({ ...stored, refreshToken: "revoked" }));
    const listener = vi.fn();
    session.subscribe(listener);
    clock.now += 700_000;

    expect(await session.accessToken()).toBeNull();

    expect(session.getState().status).toBe("anonymous");
    expect(session.endReason()).toBe("expired");
    expect(listener).toHaveBeenCalled();
  });

  test.each([["network" as const], [503], [429]])(
    "a refresh that fails with %s keeps the session",
    async (failure) => {
      const { tab, server, clock } = browser();
      const session = tab();
      await session.login("ana@example.es", "right");
      clock.now += 700_000;
      server.fail(failure);

      await expect(session.accessToken()).rejects.toBeInstanceOf(ApiError);
      expect(session.getState().status).toBe("authenticated");

      server.fail(null);
      expect(await session.accessToken()).not.toBeNull();
    },
  );
});

describe("ending and odd states", () => {
  test("logout clears the tokens in every tab", async () => {
    const { tab } = browser();
    const [one, two] = [tab(), tab()];
    await one.login("ana@example.es", "right");

    await one.logout();

    expect(one.endReason()).toBe("logout");
    expect(two.getState().status).toBe("anonymous");
    expect(await two.accessToken()).toBeNull();
  });

  test("logout revokes the refresh token on the server, so a copy of it is worthless", async () => {
    const { tab, server, storage } = browser();
    const session = tab();
    await session.login("ana@example.es", "right");
    const stolen = storage.getItem("hub.session") as string;

    await session.logout();

    expect(server.calls.revoked).toEqual([JSON.parse(stolen).refreshToken]);
    // Someone who copied the tokens before the sign-out cannot refresh them.
    storage.setItem("hub.session", stolen);
    expect(await session.refresh(JSON.parse(stolen).accessToken)).toBeNull();
    expect(session.endReason()).toBe("expired");
  });

  test("the tabs are signed out before the server answers", async () => {
    const { tab, server } = browser();
    const [one, two] = [tab(), tab()];
    await one.login("ana@example.es", "right");

    const leaving = one.logout();

    expect(two.getState().status).toBe("anonymous");
    await leaving;
    expect(server.calls.revoked).toHaveLength(1);
  });

  test.each([["network" as const], [404], [503]])(
    "logout still signs out when the revoke request fails with %s",
    async (failure) => {
      const { tab, server } = browser();
      const [one, two] = [tab(), tab()];
      await one.login("ana@example.es", "right");
      server.fail(failure);

      await expect(one.logout()).resolves.toBeUndefined();

      expect(one.getState().status).toBe("anonymous");
      expect(two.getState().status).toBe("anonymous");
      expect(one.endReason()).toBe("logout");
    },
  );

  test("logout with nobody signed in asks the server nothing", async () => {
    const { tab, server } = browser();
    await tab().logout();
    expect(server.calls.revoked).toEqual([]);
  });

  test("the state object is stable until the tokens change", async () => {
    const { tab } = browser();
    const session = tab();
    await session.login("ana@example.es", "right");
    expect(session.getState()).toBe(session.getState());
  });

  test("damaged storage is the same as no session", async () => {
    const { tab, storage } = browser();
    storage.setItem("hub.session", "{not json");
    const session = tab();
    expect(session.getState().status).toBe("anonymous");
    expect(await session.accessToken()).toBeNull();
    storage.setItem("hub.session", JSON.stringify({ accessToken: "a.b.c" }));
    expect(session.getState().status).toBe("anonymous");
  });
});
