import { createFileRoute, notFound } from "@tanstack/react-router";
import { isApiError } from "@/api";
import { NoteNotFound } from "@/features/notes/NoteNotFound";
import { NoteTitle } from "@/features/notes/NoteTitle";
import { noteQuery } from "@/features/notes/queries";
import { isId } from "@/lib/prefixed-id";

// /app/notes/<id>/*: loads the note once for its pages, and answers "not
// found" inside the shell for an id that is malformed or that the API does
// not know (or will not show this person: it answers 404 for both).
export const Route = createFileRoute("/app/notes/$id")({
  loader: async ({ context: { queryClient }, params: { id } }) => {
    if (!isId("note", id)) throw notFound();
    try {
      await queryClient.ensureQueryData(noteQuery(id));
    } catch (error) {
      if (isApiError(error) && error.status === 404) throw notFound();
      throw error;
    }
  },
  staticData: { crumb: ({ params }) => <NoteTitle id={params.id ?? ""} /> },
  notFoundComponent: NoteNotFound,
});
