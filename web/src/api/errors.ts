/** One thing that is wrong with a request: a JSON:API error object, read. */
export interface Problem {
  /** What gets translated (the error's `code`). */
  slug: string;
  /** The values its sentence mentions (the error's `meta`). */
  params: Record<string, unknown>;
  /**
   * The value it is about, when it is about one: an attribute (`title`), a
   * relationship (`leader`) or an argument of an action (`reason`).
   */
  attribute?: string;
}

/**
 * The one error type the app handles. Every hub API answers a failure as
 * `{ errors: [{ code, title, source?, meta? }] }` (hub-backend, i18n.md).
 * `title` is English for developers, so it is never shown and never parsed.
 * There are several problems only when several attributes were refused at
 * once; `slug` and `params` are the first one's, which is enough outside a
 * form.
 */
export class ApiError extends Error {
  readonly status: number;
  readonly problems: readonly Problem[];
  readonly slug: string;
  readonly params: Record<string, unknown>;
  /** From `Retry-After`, when the server sent one (429). */
  readonly retryAfterSeconds: number | undefined;

  /** With the slug of its only problem, or with all of them. */
  constructor(
    status: number,
    problem: string | readonly [Problem, ...Problem[]],
    params: Record<string, unknown> = {},
    retryAfterSeconds?: number,
  ) {
    const problems = typeof problem === "string" ? ([{ slug: problem, params }] as const) : problem;
    super(problems[0].slug);
    this.name = "ApiError";
    this.status = status;
    this.problems = problems;
    this.slug = problems[0].slug;
    this.params = problems[0].params;
    this.retryAfterSeconds = retryAfterSeconds;
  }
}

/**
 * Slugs this app produces itself, for failures the API never describes:
 * no connection, a login the token endpoint refused (it speaks OAuth, not
 * JSON:API), and an answer that is not a hub error at all (a proxy's HTML
 * page). Each needs a translation, like the API's own slugs.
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
  const [first, ...rest] = isRecord(body) && Array.isArray(body.errors) ? body.errors.flatMap(problem) : [];
  if (first) return new ApiError(response.status, [first, ...rest], {}, retryAfter);
  return new ApiError(response.status, response.status === 429 ? "rate-limited" : "unknown", {}, retryAfter);
}

const ATTRIBUTE = /^\/(?:data\/(?:attributes|relationships)|meta)\/([^/]+)/;

/** An error object as a `Problem`; nothing if it is not one. */
function problem(error: unknown): Problem[] {
  if (!isRecord(error) || typeof error.code !== "string") return [];
  const pointer = isRecord(error.source) ? error.source.pointer : undefined;
  const attribute = typeof pointer === "string" ? ATTRIBUTE.exec(pointer)?.[1] : undefined;
  return [
    {
      slug: error.code,
      params: isRecord(error.meta) ? error.meta : {},
      ...(attribute !== undefined && { attribute }),
    },
  ];
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}
