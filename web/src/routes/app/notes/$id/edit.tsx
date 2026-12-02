import { createFileRoute, Link, useNavigate } from "@tanstack/react-router";
import { useTranslation } from "react-i18next";
import { EditNoteScreen } from "@/features/notes/EditNoteScreen";
import { buttonVariants } from "@/ui/button";

export const Route = createFileRoute("/app/notes/$id/edit")({
  staticData: { crumb: "notes.edit" },
  component: EditNote,
});

function EditNote() {
  const { t } = useTranslation();
  const { id } = Route.useParams();
  const navigate = useNavigate();
  return (
    <EditNoteScreen
      id={id}
      cancel={
        <Link to="/app/notes/$id" params={{ id }} className={buttonVariants({ variant: "ghost" })}>
          {t("common.cancel")}
        </Link>
      }
      onEdited={(title) =>
        void navigate({
          to: "/app/notes/$id",
          params: { id },
          state: (state) => ({ ...state, notice: { kind: "edited", title } }),
        })
      }
    />
  );
}
