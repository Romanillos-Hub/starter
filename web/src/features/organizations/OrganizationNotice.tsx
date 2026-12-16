import { useRouterState } from "@tanstack/react-router";
import { useTranslation } from "react-i18next";
import { Alert, AlertDescription } from "@/ui/alert";

export type OrganizationNotice = { kind: "registered" | "renamed" | "left"; name: string };

/** What a command just did, on the page it led to. See `NoteNotice`. */
export function OrganizationNoticeAlert() {
  const { t } = useTranslation();
  const notice = useRouterState({ select: (state) => state.location.state.organizationNotice });
  if (!notice) return null;
  return (
    <Alert tone="success" role="status">
      <AlertDescription>{t(`organizations.done.${notice.kind}`, { name: notice.name })}</AlertDescription>
    </Alert>
  );
}

export function dropOrganizationNoticeOnReload() {
  const state = window.history.state as { organizationNotice?: unknown } | null;
  if (state?.organizationNotice) window.history.replaceState({ ...state, organizationNotice: undefined }, "");
}
