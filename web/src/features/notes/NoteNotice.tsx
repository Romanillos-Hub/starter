import { useRouterState } from "@tanstack/react-router";
import { useTranslation } from "react-i18next";
import { Alert, AlertDescription } from "@/ui/alert";

export type NoteNotice = { kind: "written" | "edited" | "deleted"; title: string };

/**
 * "He guardado «X»" on the page a command led to. The notice travels in the
 * history entry's state (the route that navigates puts it there), so it is
 * gone on the next navigation, and `dropNoticeOnReload()` (main.tsx) clears
 * it when the page is reloaded. Read from the router on every render, not
 * copied into component state: a screen that remounts still shows it.
 */
export function NoteNoticeAlert() {
  const { t } = useTranslation();
  const notice = useRouterState({ select: (state) => state.location.state.notice });
  if (!notice) return null;
  return (
    <Alert tone="success" role="status">
      <AlertDescription>{t(`notes.done.${notice.kind}`, { title: notice.title })}</AlertDescription>
    </Alert>
  );
}

/** A reload is not the moment a command finished: forget the notice before the router reads it. */
export function dropNoticeOnReload() {
  const state = window.history.state as { notice?: unknown } | null;
  if (state?.notice) window.history.replaceState({ ...state, notice: undefined }, "");
}
