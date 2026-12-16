import { createFileRoute, type ErrorComponentProps, notFound, useRouter } from "@tanstack/react-router";
import { isApiError } from "@/api";
import { ActivityNotFound } from "@/features/activities/ActivityNotFound";
import { ActivityTitle } from "@/features/activities/ActivityTitle";
import { activityQuery } from "@/features/activities/queries";
import { RouteError } from "@/features/shell/RouteError";
import { isId } from "@/lib/prefixed-id";

export const Route = createFileRoute("/app/activities/$id")({
  loader: async ({ context: { queryClient }, params: { id } }) => {
    if (!isId("act", id)) throw notFound();
    try {
      await queryClient.ensureQueryData(activityQuery(id));
    } catch (error) {
      if (isApiError(error) && error.status === 404) throw notFound();
      throw error;
    }
  },
  staticData: { crumb: ({ params }) => <ActivityTitle id={params.id ?? ""} /> },
  notFoundComponent: ActivityNotFound,
  errorComponent: Failed,
});

function Failed({ error, reset }: ErrorComponentProps) {
  const router = useRouter();
  return (
    <RouteError
      size="region"
      error={error}
      home={null}
      onRetry={() => {
        reset();
        void router.invalidate();
      }}
    />
  );
}
