import { createFileRoute } from "@tanstack/react-router";
import { ActivityScreen } from "@/features/activities/ActivityScreen";

export const Route = createFileRoute("/app/activities/$id/")({ component: Activity });

function Activity() {
  return <ActivityScreen id={Route.useParams().id} />;
}
