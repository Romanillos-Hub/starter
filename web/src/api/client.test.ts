import { afterEach, expect, test, vi } from "vitest";
import { createApiClient, data } from "./client";
import { ApiError } from "./errors";
import type { Session } from "./session";

interface Paths {
  "/things": {
    get: { responses: { 200: { content: { "application/json": { id: string }[] } } } };
    post: {
      requestBody: { content: { "application/json": { name: string } } };
      responses: { 201: { content?: never } };
    };
  };
}

function fakeSession(tokens: (string | null)[]): Session & { refreshed: (string | undefined)[] } {
  let current = tokens.shift() ?? null;
  const refreshed: (string | undefined)[] = [];
  return {
    refreshed,
    accessToken: async () => current,
    refresh: async (rejected) => {
      refreshed.push(rejected);
      current = tokens.shift() ?? null;
      return current;
    },
  } as Session & { refreshed: (string | undefined)[] };
}

const json = (status: number, body: unknown, headers: Record<string, string> = {}) =>
  new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json", ...headers } });

function stubFetch(...responses: (Response | Error)[]) {
  const seen: { url: string; authorization: string | null; body: string }[] = [];
  vi.stubGlobal(
    "fetch",
    vi.fn(async (input: Request) => {
      seen.push({
        url: input.url,
        authorization: input.headers.get("authorization"),
        body: await input.text(),
      });
      const next = responses.shift();
      if (next instanceof Error) throw next;
      return next as Response;
    }),
  );
  return seen;
}

afterEach(() => vi.unstubAllGlobals());

test("sends the bearer token under /api and returns the body", async () => {
  const seen = stubFetch(json(200, [{ id: "a" }]));
  const api = createApiClient<Paths>(fakeSession(["token-1"]));

  expect(await data(api.GET("/things"))).toEqual([{ id: "a" }]);
  expect(new URL(seen[0]?.url ?? "").pathname).toBe("/api/things");
  expect(seen[0]?.authorization).toBe("Bearer token-1");
});

test("a 401 is retried once with a new token and the same body", async () => {
  const seen = stubFetch(
    json(401, { slug: "unauthenticated", message: "x" }),
    new Response(null, { status: 201 }),
  );
  const session = fakeSession(["old", "new"]);
  const api = createApiClient<Paths>(session);

  await api.POST("/things", { body: { name: "sabina" } });

  expect(session.refreshed).toEqual(["old"]);
  expect(seen.map((r) => r.authorization)).toEqual(["Bearer old", "Bearer new"]);
  expect(seen[1]?.body).toBe(JSON.stringify({ name: "sabina" }));
});

test("when the session cannot be renewed the 401 is thrown, not retried", async () => {
  const seen = stubFetch(json(401, { slug: "unauthenticated", message: "x" }));
  const api = createApiClient<Paths>(fakeSession(["old", null]));

  await expect(api.GET("/things")).rejects.toMatchObject({ status: 401, slug: "unauthenticated" });
  expect(seen).toHaveLength(1);
});

test("a failure is thrown with the slug and params the API sent", async () => {
  stubFetch(
    json(400, {
      slug: "booking-invalid-seats",
      message: "seats must be between 1 and 8",
      params: { min: 1, max: 8 },
    }),
  );
  const api = createApiClient<Paths>(fakeSession(["t"]));

  const error = await api.POST("/things", { body: { name: "" } }).catch((e) => e);

  expect(error).toBeInstanceOf(ApiError);
  expect(error).toMatchObject({ status: 400, slug: "booking-invalid-seats", params: { min: 1, max: 8 } });
});

test("rate limiting carries Retry-After", async () => {
  stubFetch(json(429, { slug: "rate-limited", message: "slow down" }, { "retry-after": "12" }));
  const api = createApiClient<Paths>(fakeSession(["t"]));
  await expect(api.GET("/things")).rejects.toMatchObject({ slug: "rate-limited", retryAfterSeconds: 12 });
});

test("an answer that is not a hub error (a proxy's page) is 'unknown'", async () => {
  stubFetch(new Response("<html>Bad Gateway</html>", { status: 502 }));
  const api = createApiClient<Paths>(fakeSession(["t"]));
  await expect(api.GET("/things")).rejects.toMatchObject({ status: 502, slug: "unknown" });
});

test("no connection is the 'network' slug", async () => {
  stubFetch(new TypeError("Failed to fetch"));
  const api = createApiClient<Paths>(fakeSession(["t"]));
  await expect(api.GET("/things")).rejects.toMatchObject({ status: 0, slug: "network" });
});

test("anonymous requests carry no token", async () => {
  const seen = stubFetch(json(200, []));
  await createApiClient<Paths>(fakeSession([null])).GET("/things");
  expect(seen[0]?.authorization).toBeNull();
});
