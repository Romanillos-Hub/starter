/**
 * The one error type the app handles. Every hub API answers a failure as
 * `{ slug, message, params? }` (hub-backend, i18n.md): `slug` is what gets
 * translated, `params` fills the sentence, and `message` is English for
 * developers, so it is never shown and never parsed.
 */
export class ApiError extends Error {
  readonly status: number;
  readonly slug: string;
  readonly params: Record<string, unknown>;
  /** From `Retry-After`, when the server sent one (429). */
  readonly retryAfterSeconds: number | undefined;

  constructor(
    status: number,
    slug: string,
    params: Record<string, unknown> = {},
    retryAfterSeconds?: number,
  ) {
    super(slug);
    this.name = "ApiError";
    this.status = status;
    this.slug = slug;
    this.params = params;
    this.retryAfterSeconds = retryAfterSeconds;
  }
}

/**
 * Slugs this app produces itself, for failures the API never describes:
 * no connection, a login the token endpoint refused (it speaks OAuth, not
 * the hub shape), and an answer that is not a hub error at all (a proxy's
 * HTML page). Each needs a translation, like the API's own slugs.
 */
export const CLIENT_SLUGS = ["network", "invalid-credentials", "unknown"] as const;

export function isApiError(error: unknown): error is ApiError {
  return error instanceof ApiError;
}

export function networkError(): ApiError {
  return new ApiError(0, "network");
}

/** Read a failed response. Never throws: a body that is not a hub error becomes `unknown`. */
export async function errorFromResponse(response: Response): Promise<ApiError> {
  const header = Number(response.headers.get("retry-after"));
  const retryAfter = Number.isFinite(header) && header > 0 ? Math.ceil(header) : undefined;
  let body: unknown;
  try {
    body = await response.clone().json();
  } catch {
    body = undefined;
  }
  if (isRecord(body) && typeof body.slug === "string") {
    return new ApiError(response.status, body.slug, isRecord(body.params) ? body.params : {}, retryAfter);
  }
  return new ApiError(response.status, response.status === 429 ? "rate-limited" : "unknown", {}, retryAfter);
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}
