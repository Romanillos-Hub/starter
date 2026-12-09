import { createFileRoute, useNavigate } from "@tanstack/react-router";
import { FileScreen } from "@/features/files/FileScreen";

export const Route = createFileRoute("/app/files/$id/")({ component: File });

function File() {
  const { id } = Route.useParams();
  const navigate = useNavigate();
  return (
    <FileScreen
      id={id}
      onDeleted={(name) =>
        navigate({
          to: "/app/files",
          state: (state) => ({ ...state, fileNotice: { kind: "deleted", name } }),
        })
      }
    />
  );
}
