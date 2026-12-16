import { createFileRoute, Link, useNavigate } from "@tanstack/react-router";
import { useTranslation } from "react-i18next";
import { RegisterOrganizationScreen } from "@/features/organizations/RegisterOrganizationScreen";
import { buttonVariants } from "@/ui/button";

export const Route = createFileRoute("/app/organizations/new")({
  staticData: { crumb: "organizations.new" },
  component: Register,
});

function Register() {
  const { t } = useTranslation();
  const navigate = useNavigate();
  return (
    <RegisterOrganizationScreen
      cancel={
        <Link to="/app/organizations" className={buttonVariants({ variant: "ghost" })}>
          {t("common.cancel")}
        </Link>
      }
      onRegistered={(id, name) =>
        navigate({
          to: "/app/organizations/$id",
          params: { id },
          state: (state) => ({ ...state, organizationNotice: { kind: "registered", name } }),
        })
      }
    />
  );
}
