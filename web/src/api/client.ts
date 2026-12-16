import createClient, { type Client, type Middleware } from "openapi-fetch";
import { errorFromResponse, networkError } from "./errors";
import { MEDIA_TYPE } from "./jsonapi";
import type { Session } from "./session";

/**
 * A typed client for one OpenAPI spec, with the behaviours every hub API
 * call needs:
 * - a body is sent as JSON:API, the only type the API takes;
 * - the bearer token is attached, refreshed first when it is about to
 *   expire, and a request the API still rejects with 401 is retried once
 *   with a new token;
 * - any failure is THROWN as an `ApiError` (slugs + params), so callers and
 *   TanStack Query see one error type and `data` is the success body.
 */
export function createApiClient<Paths extends {}>(session: Session, baseUrl = "/api"): Client<Paths> {
  // Bodies can be read once, so a copy of each request is kept until its
  // response arrives, in case it has to be sent again.
  const sent = new Map<string, { copy: Request; token: string | null }>();

  const auth: Middleware = {
    async onRequest({ request, id }) {
      if (request.headers.has("content-type")) request.headers.set("content-type", MEDIA_TYPE);
      const token = await session.accessToken();
      if (token) request.headers.set("authorization", `Bearer ${token}`);
      sent.set(id, { copy: request.clone(), token });
      return request;
    },
    async onResponse({ response, id }) {
      const original = sent.get(id);
      sent.delete(id);
      if (response.status !== 401 || !original?.token) return undefined;
      const token = await session.refresh(original.token);
      if (!token) return undefined;
      original.copy.headers.set("authorization", `Bearer ${token}`);
      return fetch(original.copy);
    },
    onError({ id }) {
      sent.delete(id);
    },
  };

  const errors: Middleware = {
    async onResponse({ response }) {
      if (!response.ok) throw await errorFromResponse(response);
      return undefined;
    },
    onError({ error }) {
      // An abort is the caller's own doing (a query was cancelled).
      if (error instanceof DOMException && error.name === "AbortError") return undefined;
      return error instanceof Error && error.name === "ApiError" ? error : networkError();
    },
  };

  // Absolute, so the same code runs where relative URLs do not (tests, workers).
  const client = createClient<Paths>({
    baseUrl: new URL(baseUrl, window.location.origin).href,
    headers: { accept: MEDIA_TYPE },
    // `include=activity,participant`: a list is one parameter.
    querySerializer: { array: { style: "form", explode: false } },
    // Looked up at call time, so a test (or a wrapper installed later) can replace it.
    fetch: (request) => globalThis.fetch(request),
  });
  // Response handlers run in reverse order: `auth` gets its chance to retry
  // a 401 before `errors` turns what is left into an exception.
  client.use(errors, auth);
  return client;
}

/** The success body of a call. Failures have already been thrown as `ApiError`. */
export async function data<T>(call: Promise<{ data?: T }>): Promise<T> {
  return (await call).data as T;
}
