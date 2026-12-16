import { expect, test } from "vitest";
import { ApiError } from "./errors";
import type { Session } from "./session";
import { createUploader } from "./upload";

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

type Answer = { status: number; body?: unknown; headers?: Record<string, string> } | "network" | "hang";

/** A stand-in for XMLHttpRequest that answers from a script and records what was sent. */
function fakeXhr(...answers: Answer[]) {
  const sent: { method: string; url: string; authorization: string | null; form: FormData }[] = [];
  const instances: FakeXhr[] = [];
  class FakeXhr {
    status = 0;
    responseText = "";
    headers: Record<string, string> = {};
    request: { method: string; url: string; authorization: string | null } = {
      method: "",
      url: "",
      authorization: null,
    };
    upload: { onprogress: ((e: ProgressEvent) => void) | null } = { onprogress: null };
    onload: (() => void) | null = null;
    onerror: (() => void) | null = null;
    onabort: (() => void) | null = null;
    open(method: string, url: string) {
      this.request.method = method;
      this.request.url = url;
    }
    setRequestHeader(name: string, value: string) {
      if (name === "authorization") this.request.authorization = value;
    }
    getResponseHeader(name: string) {
      return this.headers[name] ?? null;
    }
    abort() {
      this.onabort?.();
    }
    send(form: FormData) {
      sent.push({ ...this.request, form });
      instances.push(this);
      const answer = answers.shift() ?? "network";
      queueMicrotask(() => {
        if (answer === "hang") return;
        if (answer === "network") return this.onerror?.();
        this.upload.onprogress?.({ lengthComputable: true, loaded: 5, total: 10 } as ProgressEvent);
        this.upload.onprogress?.({ lengthComputable: true, loaded: 10, total: 10 } as ProgressEvent);
        this.status = answer.status;
        this.responseText = answer.body === undefined ? "" : JSON.stringify(answer.body);
        this.headers = answer.headers ?? {};
        this.onload?.();
      });
    }
  }
  return { sent, instances, xhr: () => new FakeXhr() as unknown as XMLHttpRequest };
}

const file = () => new File(["hola"], "notas.txt", { type: "text/plain" });

test("sends the file and the fields as multipart with the bearer token, and reports progress", async () => {
  const fake = fakeXhr({ status: 201, body: { data: { id: "1" } } });
  const upload = createUploader(fakeSession(["token-1"]), "/api", fake);
  const progress: [number, number][] = [];

  const result = await upload({
    method: "POST",
    path: "/files",
    file: file(),
    fields: { id: "1" },
    onProgress: (sent, total) => progress.push([sent, total]),
  });

  expect(result).toEqual({ data: { id: "1" } });
  expect(new URL(fake.sent[0]?.url ?? "").pathname).toBe("/api/files");
  expect(fake.sent[0]?.method).toBe("POST");
  expect(fake.sent[0]?.authorization).toBe("Bearer token-1");
  expect(fake.sent[0]?.form.get("id")).toBe("1");
  expect((fake.sent[0]?.form.get("file") as File | undefined)?.name).toBe("notas.txt");
  expect(progress).toEqual([
    [5, 10],
    [10, 10],
  ]);
});

test("a 401 is sent once more with a refreshed token", async () => {
  const fake = fakeXhr(
    { status: 401, body: { errors: [{ status: "401", code: "unauthenticated", title: "" }] } },
    { status: 200, body: {} },
  );
  const session = fakeSession(["old", "new"]);
  const upload = createUploader(session, "/api", fake);

  await upload({ method: "PUT", path: "/files/1/content", file: file() });

  expect(session.refreshed).toEqual(["old"]);
  expect(fake.sent.map((s) => s.authorization)).toEqual(["Bearer old", "Bearer new"]);
});

test("a refused upload is thrown as an ApiError with its slug and params", async () => {
  const fake = fakeXhr({
    status: 413,
    body: { errors: [{ status: "413", code: "file-too-large", title: "x", meta: { max: 10 } }] },
  });
  const upload = createUploader(fakeSession(["t"]), "/api", fake);

  const error = await upload({ method: "POST", path: "/files", file: file() }).catch((e: unknown) => e);
  expect(error).toBeInstanceOf(ApiError);
  expect(error).toMatchObject({ status: 413, slug: "file-too-large", params: { max: 10 } });
});

test("no answer at all is the network error, and an answer that is not ours is unknown", async () => {
  const upload = createUploader(fakeSession(["t"]), "/api", fakeXhr("network", { status: 502 }));
  await expect(upload({ method: "POST", path: "/files", file: file() })).rejects.toMatchObject({
    slug: "network",
  });
  await expect(upload({ method: "POST", path: "/files", file: file() })).rejects.toMatchObject({
    status: 502,
    slug: "unknown",
  });
});

test("aborting rejects like fetch does", async () => {
  const fake = fakeXhr("hang");
  const upload = createUploader(fakeSession(["t"]), "/api", fake);
  const controller = new AbortController();

  const pending = upload({ method: "POST", path: "/files", file: file(), signal: controller.signal });
  await Promise.resolve();
  await Promise.resolve();
  controller.abort();
  await expect(pending).rejects.toMatchObject({ name: "AbortError" });
});
