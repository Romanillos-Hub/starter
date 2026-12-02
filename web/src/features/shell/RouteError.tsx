import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { isApiError } from "@/api";
import { errorMessage } from "@/i18n";
import { Button } from "@/ui/button";
import { PageMessage } from "@/ui/page-message";

/**
 * What a page shows when it could not be shown. Which page depends on the
 * error's status, never on its text:
 * - 403: the person is signed in and may not see this. Not an error to
 *   retry, so the only action is the way home.
 * - anything else: say what failed (translated by slug) and offer to retry.
 * A 401 never arrives here: the API client renews the session or the app
 * sends the person to sign in again.
 */
export function RouteError({
  error,
  onRetry,
  home,
  size = "page",
}: {
  error: unknown;
  onRetry: () => void;
  home: ReactNode;
  /** "region" inside the shell, which keeps the person's navigation on screen. */
  size?: "page" | "region";
}) {
  const { t } = useTranslation();
  if (isApiError(error) && error.status === 403) {
    return (
      <PageMessage size={size} title={t("forbidden.title")} action={home}>
        {t("forbidden.body")}
      </PageMessage>
    );
  }
  return (
    <PageMessage
      size={size}
      title={t("failed.title")}
      action={
        <Button variant="outline" onClick={onRetry}>
          {t("common.retry")}
        </Button>
      }
    >
      {errorMessage(error)}
    </PageMessage>
  );
}
