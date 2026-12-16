import { infiniteQueryOptions, queryOptions, useMutation, useQueryClient } from "@tanstack/react-query";
import { data, type Flat, filesApi, flatten, flattenPage, upload } from "@/api";
import type { components } from "@/api/file";

type Schemas = components["schemas"];
export type StoredFile = Flat<Schemas["FileResource"]>;
export type FileLinks = Flat<Schemas["FileLinksResource"]>;

/**
 * The upload limit the server enforces by default (`UPLOAD_MAX_BYTES`,
 * api/openapi/file.yaml). The screen checks it first to save a pointless
 * upload; the server stays the judge, and its error carries its own limit.
 */
export const MAX_MB = 10;
export const MAX_BYTES = MAX_MB * 1024 * 1024;

// Every key of this context starts with its name.
const keys = {
  list: ["files", "list"] as const,
  one: (id: string) => ["files", "one", id] as const,
  links: (id: string) => ["files", "links", id] as const,
};

/** The list, a page at a time; `data` is every row loaded so far. */
export const filesQuery = infiniteQueryOptions({
  queryKey: keys.list,
  queryFn: async ({ pageParam, signal }) =>
    flattenPage(
      await data(filesApi.GET("/files", { params: { query: { "page[after]": pageParam } }, signal })),
    ),
  initialPageParam: undefined as string | undefined,
  getNextPageParam: (page) => page.next,
  select: ({ pages }) => pages.flatMap((page) => page.items),
});

export const fileQuery = (id: string) =>
  queryOptions({
    queryKey: keys.one(id),
    queryFn: async ({ signal }) =>
      flatten(await data(filesApi.GET("/files/{id}", { params: { path: { id } }, signal }))),
  });

/**
 * Signed links to the bytes. They work for five minutes, so they are asked
 * again a minute before: an `<img>` or a link on screen never holds a dead one.
 */
const LINKS_FRESH_MS = 4 * 60 * 1000;
export const fileLinksQuery = (id: string) =>
  queryOptions({
    queryKey: keys.links(id),
    queryFn: async ({ signal }) =>
      flatten(await data(filesApi.GET("/files/{id}/links", { params: { path: { id } }, signal }))),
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

/** Like notes: the answer is the file as saved, and the list is asked again. */
function useSaved() {
  const queryClient = useQueryClient();
  return (file: StoredFile) => {
    queryClient.setQueryData(fileQuery(file.id).queryKey, file);
    return Promise.all([
      queryClient.invalidateQueries({ queryKey: keys.list }),
      // Whether there is something to view depends on the new bytes.
      queryClient.invalidateQueries({ queryKey: keys.links(file.id) }),
    ]);
  };
}

export function useUploadFile() {
  return useMutation({
    mutationFn: async ({ id, ...sending }: Sending & { id: string }) =>
      flatten(
        await upload<Schemas["FileDocument"]>({ method: "POST", path: "/files", fields: { id }, ...sending }),
      ),
    onSuccess: useSaved(),
  });
}

export function useReplaceFile(id: string) {
  return useMutation({
    mutationFn: async (sending: Sending) =>
      flatten(
        await upload<Schemas["FileDocument"]>({ method: "PUT", path: `/files/${id}/content`, ...sending }),
      ),
    onSuccess: useSaved(),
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
