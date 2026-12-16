import { createFileRoute, type ErrorComponentProps, useRouter } from "@tanstack/react-router";
import { SignUpsScreen } from "@/features/activities/SignUpsScreen";
import { RouteError } from "@/features/shell/RouteError";

export const Route = createFileRoute("/app/sign-ups")({
  staticData: { crumb: "signUps.title" },
  component: SignUpsScreen,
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
