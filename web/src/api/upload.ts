import { errorFromResponse, networkError } from "./errors";
import { MEDIA_TYPE } from "./jsonapi";
import type { Session } from "./session";

/**
 * Sending a file to the API, with progress.
 *
 * `fetch` cannot report how much of a request body has been sent, so
 * uploads go through `XMLHttpRequest`, and this is the one place that uses
 * it. It keeps the rules of `createApiClient`: the bearer token comes from
 * the session (refreshed first when it is about to expire), a request the
 * API rejects with 401 is sent once more with a new token, and any failure
 * is thrown as an `ApiError` (slugs + params) for `errorMessage()`.
 *
 * The body is `multipart/form-data` built from `fields` plus the file under
 * `file`; the server decides the file's type from its bytes, so nothing the
 * browser says about it is trusted or needed.
 */
export interface UploadRequest {
  method: "POST" | "PUT";
  /** Relative to the API base, as in the spec: `/files`, `/files/{id}/content`. */
  path: string;
  file: File;
  /** Small text fields sent before the file (an id). */
  fields?: Record<string, string>;
  /** Bytes sent so far and in all. Called often; keep it cheap. */
  onProgress?: (sent: number, total: number) => void;
  /** Aborting rejects with a `DOMException` named `AbortError`, like `fetch`. */
  signal?: AbortSignal;
}

/** Resolves to the document the API answers: `upload<FileDocument>(...)`. */
export type Upload = <Document>(request: UploadRequest) => Promise<Document>;

export interface UploaderDeps {
  /** A new request object; replaced in tests. */
  xhr: () => XMLHttpRequest;
}

export function createUploader(
  session: Session,
  baseUrl = "/api",
  deps: UploaderDeps = { xhr: () => new XMLHttpRequest() },
): Upload {
  const base = new URL(baseUrl, window.location.origin).href.replace(/\/$/, "");

  const send = (request: UploadRequest, token: string | null) =>
    new Promise<XMLHttpRequest>((resolve, reject) => {
      const xhr = deps.xhr();
      const abort = () => xhr.abort();
      const done = () => request.signal?.removeEventListener("abort", abort);
      xhr.open(request.method, `${base}${request.path}`);
      xhr.setRequestHeader("accept", MEDIA_TYPE);
      if (token) xhr.setRequestHeader("authorization", `Bearer ${token}`);
      xhr.upload.onprogress = (event) => {
        if (event.lengthComputable) request.onProgress?.(event.loaded, event.total);
      };
      xhr.onload = () => {
        done();
        resolve(xhr);
      };
      xhr.onerror = () => {
        done();
        reject(networkError());
      };
      xhr.onabort = () => {
        done();
        reject(new DOMException("The upload was aborted.", "AbortError"));
      };
      if (request.signal?.aborted) {
        reject(new DOMException("The upload was aborted.", "AbortError"));
        return;
      }
      request.signal?.addEventListener("abort", abort);
      const form = new FormData();
      for (const [name, value] of Object.entries(request.fields ?? {})) form.append(name, value);
      form.append("file", request.file, request.file.name);
      xhr.send(form);
    });

  return async (request) => {
    const token = await session.accessToken();
    let xhr = await send(request, token);
    if (xhr.status === 401 && token) {
      const fresh = await session.refresh(token);
      if (fresh) xhr = await send(request, fresh);
    }
    if (xhr.status < 200 || xhr.status >= 300) throw await errorFromResponse(asResponse(xhr));
    return JSON.parse(xhr.responseText);
  };
}

/** The parts of a finished request `errorFromResponse` reads. */
function asResponse(xhr: XMLHttpRequest): Response {
  const headers = new Headers();
  const retryAfter = xhr.getResponseHeader("retry-after");
  if (retryAfter) headers.set("retry-after", retryAfter);
  // A Response cannot carry a status outside 200..599 (0 means no answer).
  const status = xhr.status >= 200 && xhr.status <= 599 ? xhr.status : 500;
  return new Response(xhr.responseText || null, { status, headers });
}
