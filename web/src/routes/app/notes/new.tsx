import { createFileRoute, Link, useNavigate } from "@tanstack/react-router";
import { useTranslation } from "react-i18next";
import { WriteNoteScreen } from "@/features/notes/WriteNoteScreen";
import { buttonVariants } from "@/ui/button";

export const Route = createFileRoute("/app/notes/new")({
  staticData: { crumb: "notes.new" },
  component: WriteNote,
});

function WriteNote() {
  const { t } = useTranslation();
  const navigate = useNavigate();
  return (
    <WriteNoteScreen
      cancel={
        <Link to="/app/notes" className={buttonVariants({ variant: "ghost" })}>
          {t("common.cancel")}
        </Link>
      }
      onWritten={(id, title) =>
        void navigate({
          to: "/app/notes/$id",
          params: { id },
          state: (state) => ({ ...state, notice: { kind: "written", title } }),
        })
      }
    />
  );
}
