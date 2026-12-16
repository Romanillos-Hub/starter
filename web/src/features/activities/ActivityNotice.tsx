import { useRouterState } from "@tanstack/react-router";
import { useTranslation } from "react-i18next";
import { Alert, AlertDescription } from "@/ui/alert";
import type { ActivityState } from "./queries";

export type ActivityNotice = { kind: "planned" | "edited"; title: string };

/** What a command just did, on the page it led to. See `NoteNotice`. */
export function ActivityNoticeAlert({ state }: { state: ActivityState }) {
  const { t } = useTranslation();
  const notice = useRouterState({ select: (state) => state.location.state.activityNotice });
  // "The draft is saved" stops being news once it is published.
  if (!notice || (notice.kind === "planned" && state !== "draft")) return null;
  return (
    <Alert tone="success" role="status">
      <AlertDescription>{t(`activities.done.${notice.kind}`, { title: notice.title })}</AlertDescription>
    </Alert>
  );
}

export function dropActivityNoticeOnReload() {
  const state = window.history.state as { activityNotice?: unknown } | null;
  if (state?.activityNotice) window.history.replaceState({ ...state, activityNotice: undefined }, "");
}
