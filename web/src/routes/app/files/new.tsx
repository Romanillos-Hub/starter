import { createFileRoute, Link, useNavigate } from "@tanstack/react-router";
import { useTranslation } from "react-i18next";
import { UploadFileScreen } from "@/features/files/UploadFileScreen";
import { buttonVariants } from "@/ui/button";

export const Route = createFileRoute("/app/files/new")({
  staticData: { crumb: "files.new" },
  component: UploadFile,
});

function UploadFile() {
  const { t } = useTranslation();
  const navigate = useNavigate();
  return (
    <UploadFileScreen
      cancel={
        <Link to="/app/files" className={buttonVariants({ variant: "ghost" })}>
          {t("common.cancel")}
        </Link>
      }
      onUploaded={(id, name) =>
        void navigate({
          to: "/app/files/$id",
          params: { id },
          state: (state) => ({ ...state, fileNotice: { kind: "uploaded", name } }),
        })
      }
    />
  );
}
