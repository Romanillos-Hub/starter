import { infiniteQueryOptions, queryOptions, useMutation, useQueryClient } from "@tanstack/react-query";
import { data, type Flat, flatten, flattenPage, notesApi } from "@/api";
import type { components } from "@/api/note";

type Schemas = components["schemas"];
export type Note = Flat<Schemas["NoteResource"]>;
export type NoteInput = Schemas["WriteNoteDocument"]["data"]["attributes"];

/** The limits the API enforces (api/openapi/note.yaml). The server stays the judge. */
export const TITLE = { max: 120 } as const;
export const BODY = { max: 10_000 } as const;

// Every key of this context starts with its name.
const keys = {
  list: ["notes", "list"] as const,
  one: (id: string) => ["notes", "one", id] as const,
};

/** The list, a page at a time; `data` is every row loaded so far. */
export const notesQuery = infiniteQueryOptions({
  queryKey: keys.list,
  queryFn: async ({ pageParam, signal }) =>
    flattenPage(
      await data(notesApi.GET("/notes", { params: { query: { "page[after]": pageParam } }, signal })),
    ),
  initialPageParam: undefined as string | undefined,
  getNextPageParam: (page) => page.next,
  select: ({ pages }) => pages.flatMap((page) => page.items),
});

export const noteQuery = (id: string) =>
  queryOptions({
    queryKey: keys.one(id),
    queryFn: async ({ signal }) =>
      flatten(await data(notesApi.GET("/notes/{id}", { params: { path: { id } }, signal }))),
  });

/**
 * Writing and editing answer the note as saved: it goes into the cache, so
 * its page shows it without asking. Its place in the list is the server's to
 * say, so the list is asked again.
 */
function useSaved() {
  const queryClient = useQueryClient();
  return (note: Note) => {
    queryClient.setQueryData(noteQuery(note.id).queryKey, note);
    return queryClient.invalidateQueries({ queryKey: keys.list });
  };
}

export function useWriteNote() {
  return useMutation({
    mutationFn: async ({ id, ...attributes }: NoteInput & { id: string }) =>
      flatten(await data(notesApi.POST("/notes", { body: { data: { type: "notes", id, attributes } } }))),
    onSuccess: useSaved(),
  });
}

export function useEditNote(id: string) {
  return useMutation({
    mutationFn: async (attributes: Partial<NoteInput>) =>
      flatten(
        await data(
          notesApi.PATCH("/notes/{id}", {
            params: { path: { id } },
            body: { data: { type: "notes", id, attributes } },
          }),
        ),
      ),
    onSuccess: useSaved(),
  });
}

/**
 * Only the list is asked again. The note itself is gone: asking for it while
 * its page is still on screen would answer 404 there. The caller removes it
 * from the cache with `forget` once it has left the page.
 */
export function useDeleteNote(id: string) {
  const queryClient = useQueryClient();
  const mutation = useMutation({
    mutationFn: () => notesApi.DELETE("/notes/{id}", { params: { path: { id } } }),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: keys.list }),
  });
  return { ...mutation, forget: () => queryClient.removeQueries({ queryKey: keys.one(id) }) };
}
