import { createFileRoute, notFound } from "@tanstack/react-router";
import { isApiError } from "@/api";
import { FileNotFound } from "@/features/files/FileNotFound";
import { FileTitle } from "@/features/files/FileTitle";
import { fileQuery } from "@/features/files/queries";
import { isId } from "@/lib/prefixed-id";

// /app/files/<id>/*: loads the file once for its pages, and answers "not
// found" inside the shell for an id that is malformed or that the API does
// not know (or will not show this person: it answers 404 for both).
export const Route = createFileRoute("/app/files/$id")({
  loader: async ({ context: { queryClient }, params: { id } }) => {
    if (!isId("file", id)) throw notFound();
    try {
      await queryClient.ensureQueryData(fileQuery(id));
    } catch (error) {
      if (isApiError(error) && error.status === 404) throw notFound();
      throw error;
    }
  },
  staticData: { crumb: ({ params }) => <FileTitle id={params.id ?? ""} /> },
  notFoundComponent: FileNotFound,
});
