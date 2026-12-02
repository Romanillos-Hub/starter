import type { QueryClient } from "@tanstack/react-query";
import {
  createRootRouteWithContext,
  type ErrorComponentProps,
  Link,
  Outlet,
  useRouter,
} from "@tanstack/react-router";
import { useTranslation } from "react-i18next";
import { RouteError } from "@/features/shell/RouteError";
import { buttonVariants } from "@/ui/button";
import { PageMessage } from "@/ui/page-message";

// Loaders get the query cache, so a page's data is fetched once whether the
// loader or the screen asks first.
export const Route = createRootRouteWithContext<{ queryClient: QueryClient }>()({
  component: Outlet,
  notFoundComponent: NotFound,
  errorComponent: Failed,
});

// Navigation is a link that looks like a button, not a button.
function HomeLink() {
  const { t } = useTranslation();
  return (
    <Link to="/" className={buttonVariants()}>
      {t("common.home")}
    </Link>
  );
}

// The server answers the app for any page-like path (deep links must work),
// so a path no route knows is the app's to explain.
function NotFound() {
  const { t } = useTranslation();
  return (
    <PageMessage title={t("notFound.title")} action={<HomeLink />}>
      {t("notFound.body")}
    </PageMessage>
  );
}

// Anything a route throws while loading or rendering: 403 becomes the
// not-allowed page, the rest the "something failed" page.
function Failed({ error, reset }: ErrorComponentProps) {
  const router = useRouter();
  return (
    <RouteError
      error={error}
      home={<HomeLink />}
      onRetry={() => {
        reset();
        void router.invalidate();
      }}
    />
  );
}
