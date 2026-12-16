import { createFileRoute, Link, useNavigate } from "@tanstack/react-router";
import { useTranslation } from "react-i18next";
import { RenameOrganizationScreen } from "@/features/organizations/RenameOrganizationScreen";
import { buttonVariants } from "@/ui/button";

export const Route = createFileRoute("/app/organizations/$id/edit")({
  staticData: { crumb: "organizations.rename" },
  component: Rename,
});

function Rename() {
  const { t } = useTranslation();
  const { id } = Route.useParams();
  const navigate = useNavigate();
  return (
    <RenameOrganizationScreen
      id={id}
      cancel={
        <Link to="/app/organizations/$id" params={{ id }} className={buttonVariants({ variant: "ghost" })}>
          {t("common.cancel")}
        </Link>
      }
      onRenamed={(name) =>
        navigate({
          to: "/app/organizations/$id",
          params: { id },
          state: (state) => ({ ...state, organizationNotice: { kind: "renamed", name } }),
        })
      }
    />
  );
}
