import { createFileRoute, useNavigate } from "@tanstack/react-router";
import { NoteScreen } from "@/features/notes/NoteScreen";

export const Route = createFileRoute("/app/notes/$id/")({ component: Note });

function Note() {
  const { id } = Route.useParams();
  const navigate = useNavigate();
  return (
    <NoteScreen
      id={id}
      onDeleted={(title) =>
        navigate({ to: "/app/notes", state: (state) => ({ ...state, notice: { kind: "deleted", title } }) })
      }
    />
  );
}
