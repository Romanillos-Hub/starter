import { createFileRoute, redirect, useRouter } from "@tanstack/react-router";
import { session } from "@/api";
import { LoginScreen } from "@/features/session/LoginScreen";
// kind:site:begin
import { useSiteUrl } from "@/features/site/useSiteUrl";
// kind:site:end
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
  // kind:site:begin
  const site = useSiteUrl();
  const home = site ? { href: site, isSite: true } : { href: "/", isSite: false };
  // kind:site:end
  // kind:app:enable const home = { href: "/", isSite: false };
  return (
    <LoginScreen
      expired={session.endReason() === "expired"}
      // navigate, not history.push: its promise resolves once the next page
      // has loaded, and the form waits for it.
      onLoggedIn={() => router.navigate({ href: safeNext(next, AFTER_LOGIN) })}
      home={home}
    />
  );
}
