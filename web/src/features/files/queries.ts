import { infiniteQueryOptions, queryOptions, useMutation, useQueryClient } from "@tanstack/react-query";
import { data, filesApi, upload } from "@/api";
import type { components } from "@/api/file";

export type StoredFile = components["schemas"]["File"];
export type FileLinks = components["schemas"]["FileLinks"];

/**
 * The upload limit the server enforces by default (`UPLOAD_MAX_BYTES`,
 * api/openapi/file.yaml). The screen checks it first to save a pointless
 * upload; the server stays the judge, and its error carries its own limit.
 */
export const MAX_MB = 10;
export const MAX_BYTES = MAX_MB * 1024 * 1024;

// Every key of this context starts with its name, so one invalidation
// refreshes everything a command may have changed.
const keys = {
  all: ["files"] as const,
  list: ["files", "list"] as const,
  one: (id: string) => ["files", "one", id] as const,
  links: (id: string) => ["files", "links", id] as const,
};

/** The list, a page at a time; `data` is every row loaded so far. */
export const filesQuery = infiniteQueryOptions({
  queryKey: keys.list,
  queryFn: ({ pageParam, signal }) =>
    data(filesApi.GET("/files", { params: { query: { cursor: pageParam } }, signal })),
  initialPageParam: undefined as string | undefined,
  getNextPageParam: (page) => page.nextCursor,
  select: ({ pages }) => pages.flatMap((page) => page.items),
});

export const fileQuery = (id: string) =>
  queryOptions({
    queryKey: keys.one(id),
    queryFn: ({ signal }) => data(filesApi.GET("/files/{id}", { params: { path: { id } }, signal })),
  });

/**
 * Signed links to the bytes. They work for five minutes, so they are asked
 * again a minute before: an `<img>` or a link on screen never holds a dead one.
 */
const LINKS_FRESH_MS = 4 * 60 * 1000;
export const fileLinksQuery = (id: string) =>
  queryOptions({
    queryKey: keys.links(id),
    queryFn: ({ signal }) => data(filesApi.GET("/files/{id}/links", { params: { path: { id } }, signal })),
    staleTime: LINKS_FRESH_MS,
    refetchInterval: LINKS_FRESH_MS,
    gcTime: LINKS_FRESH_MS,
  });

/** How much of a text file the preview shows; the rest is for downloading. */
export const TEXT_PREVIEW_CHARS = 20_000;

/**
 * A text file's start, for the preview. The signed link needs no token, so
 * a plain `fetch` on this origin reads it; React escapes what it shows.
 * Keyed by when the file changed: a replace shows the new text.
 */
export const fileTextQuery = (file: { id: string; updatedAt: string }, view: string) =>
  queryOptions({
    queryKey: [...keys.one(file.id), "text", file.updatedAt] as const,
    queryFn: async ({ signal }) => {
      const response = await fetch(view, { signal });
      if (!response.ok) throw new Error(`preview: ${response.status}`);
      const text = await response.text();
      return { text: text.slice(0, TEXT_PREVIEW_CHARS), cut: text.length > TEXT_PREVIEW_CHARS };
    },
    staleTime: Number.POSITIVE_INFINITY,
  });

export interface Sending {
  file: File;
  onProgress: (sent: number, total: number) => void;
  signal: AbortSignal;
}

// Commands return nothing (hub-backend rule 3): after one succeeds, ask again.
export function useUploadFile() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, file, onProgress, signal }: Sending & { id: string }) =>
      upload({ method: "POST", path: "/files", fields: { id }, file, onProgress, signal }),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: keys.list }),
  });
}

export function useReplaceFile(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ file, onProgress, signal }: Sending) =>
      upload({ method: "PUT", path: `/files/${id}/content`, file, onProgress, signal }),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: keys.all }),
  });
}

/** Like notes: only the list is asked again; the caller forgets the file once it has left its page. */
export function useDeleteFile(id: string) {
  const queryClient = useQueryClient();
  const mutation = useMutation({
    mutationFn: () => filesApi.DELETE("/files/{id}", { params: { path: { id } } }),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: keys.list }),
  });
  return {
    ...mutation,
    forget: () => {
      queryClient.removeQueries({ queryKey: keys.one(id) });
      queryClient.removeQueries({ queryKey: keys.links(id) });
    },
  };
}

/** What kind of thing it is, for a person: the words live in the catalogue. */
export function kindOf(contentType: string): "image" | "pdf" | "text" | "other" {
  if (contentType.startsWith("image/")) return "image";
  if (contentType === "application/pdf") return "pdf";
  if (contentType.startsWith("text/plain")) return "text";
  return "other";
}
