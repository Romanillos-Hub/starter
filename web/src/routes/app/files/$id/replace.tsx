import { createFileRoute, Link, useNavigate } from "@tanstack/react-router";
import { useTranslation } from "react-i18next";
import { ReplaceFileScreen } from "@/features/files/ReplaceFileScreen";
import { buttonVariants } from "@/ui/button";

export const Route = createFileRoute("/app/files/$id/replace")({
  staticData: { crumb: "files.replace" },
  component: ReplaceFile,
});

function ReplaceFile() {
  const { t } = useTranslation();
  const { id } = Route.useParams();
  const navigate = useNavigate();
  return (
    <ReplaceFileScreen
      id={id}
      cancel={
        <Link to="/app/files/$id" params={{ id }} className={buttonVariants({ variant: "ghost" })}>
          {t("common.cancel")}
        </Link>
      }
      onReplaced={(name) =>
        void navigate({
          to: "/app/files/$id",
          params: { id },
          state: (state) => ({ ...state, fileNotice: { kind: "replaced", name } }),
        })
      }
    />
  );
}
