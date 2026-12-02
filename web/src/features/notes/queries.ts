import { queryOptions, useMutation, useQueryClient } from "@tanstack/react-query";
import { data, notesApi } from "@/api";
import type { components } from "@/api/notes";

export type Note = components["schemas"]["Note"];
export type NoteInput = components["schemas"]["EditNote"];

/** The limits the API enforces (api/openapi/notes.yaml). The server stays the judge. */
export const TITLE = { max: 120 } as const;
export const BODY = { max: 10_000 } as const;

// Every key of this context starts with its name, so one invalidation
// refreshes everything a command may have changed.
const keys = {
  all: ["notes"] as const,
  list: ["notes", "list"] as const,
  one: (id: string) => ["notes", "one", id] as const,
};

export const notesQuery = queryOptions({
  queryKey: keys.list,
  queryFn: ({ signal }) => data(notesApi.GET("/notes", { signal })),
});

export const noteQuery = (id: string) =>
  queryOptions({
    queryKey: keys.one(id),
    queryFn: ({ signal }) => data(notesApi.GET("/notes/{id}", { params: { path: { id } }, signal })),
  });

// Commands return nothing (hub-backend rule 3): after one succeeds, ask again.
export function useWriteNote() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (note: NoteInput & { id: string }) => notesApi.POST("/notes", { body: note }),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: keys.list }),
  });
}

export function useEditNote(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (note: NoteInput) => notesApi.PUT("/notes/{id}", { params: { path: { id } }, body: note }),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: keys.all }),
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
