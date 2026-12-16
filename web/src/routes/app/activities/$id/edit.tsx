import { createFileRoute, Link, useNavigate } from "@tanstack/react-router";
import { useTranslation } from "react-i18next";
import { EditActivityScreen } from "@/features/activities/EditActivityScreen";
import { buttonVariants } from "@/ui/button";

export const Route = createFileRoute("/app/activities/$id/edit")({
  staticData: { crumb: "activities.edit" },
  component: Edit,
});

function Edit() {
  const { t } = useTranslation();
  const { id } = Route.useParams();
  const navigate = useNavigate();
  return (
    <EditActivityScreen
      id={id}
      cancel={
        <Link to="/app/activities/$id" params={{ id }} className={buttonVariants({ variant: "ghost" })}>
          {t("common.cancel")}
        </Link>
      }
      onEdited={(title) =>
        navigate({
          to: "/app/activities/$id",
          params: { id },
          state: (state) => ({ ...state, activityNotice: { kind: "edited", title } }),
        })
      }
    />
  );
}
