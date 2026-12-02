import { createFileRoute, redirect, useRouter } from "@tanstack/react-router";
import { session } from "@/api";
import { LoginScreen } from "@/features/session/LoginScreen";
import { safeNext } from "@/lib/safe-next";

// Without a valid `next`, signing in leads to the app's first page.
const AFTER_LOGIN = "/app";

export const Route = createFileRoute("/login")({
  validateSearch: (search: Record<string, unknown>): { next?: string } =>
    typeof search.next === "string" ? { next: search.next } : {},
  beforeLoad: ({ search }) => {
    if (session.getState().status === "authenticated")
      throw redirect({ href: safeNext(search.next, AFTER_LOGIN) });
  },
  component: LoginRoute,
});

function LoginRoute() {
  const { next } = Route.useSearch();
  const router = useRouter();
  return (
    <LoginScreen
      expired={session.endReason() === "expired"}
      onLoggedIn={() => router.history.push(safeNext(next, AFTER_LOGIN))}
    />
  );
}
