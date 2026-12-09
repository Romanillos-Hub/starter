import { createFileRoute, type ErrorComponentProps, Outlet, useRouter } from "@tanstack/react-router";
import { RouteError } from "@/features/shell/RouteError";

// /app/files/*: the "Archivos" step of the breadcrumb, and failures drawn inside the shell.
export const Route = createFileRoute("/app/files")({
  staticData: { crumb: "files.title" },
  component: Outlet,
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
