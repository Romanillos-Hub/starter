import { createFileRoute, Link, useNavigate } from "@tanstack/react-router";
import { useTranslation } from "react-i18next";
import { PlanActivityScreen } from "@/features/activities/PlanActivityScreen";
import { buttonVariants } from "@/ui/button";

export const Route = createFileRoute("/app/organizations/$id/activities/new")({
  staticData: { crumb: "activities.new" },
  component: Plan,
});

function Plan() {
  const { t } = useTranslation();
  const { id: organization } = Route.useParams();
  const navigate = useNavigate();
  return (
    <PlanActivityScreen
      organization={organization}
      cancel={
        <Link
          to="/app/organizations/$id"
          params={{ id: organization }}
          className={buttonVariants({ variant: "ghost" })}
        >
          {t("common.cancel")}
        </Link>
      }
      onPlanned={(id, title) =>
        navigate({
          to: "/app/activities/$id",
          params: { id },
          state: (state) => ({ ...state, activityNotice: { kind: "planned", title } }),
        })
      }
    />
  );
}
