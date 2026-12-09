import { useRouterState } from "@tanstack/react-router";
import { useTranslation } from "react-i18next";
import { Alert, AlertDescription } from "@/ui/alert";

export type FileNotice = { kind: "uploaded" | "replaced" | "deleted"; name: string };

/**
 * "He subido «X»" on the page a command led to. It travels in the history
 * entry's state like the notes' notice (see notes/NoteNotice.tsx), so it is
 * said once and a reload forgets it (`dropFileNoticeOnReload`, main.tsx).
 */
export function FileNoticeAlert() {
  const { t } = useTranslation();
  const notice = useRouterState({ select: (state) => state.location.state.fileNotice });
  if (!notice) return null;
  return (
    <Alert tone="success" role="status">
      <AlertDescription>{t(`files.done.${notice.kind}`, { name: notice.name })}</AlertDescription>
    </Alert>
  );
}

export function dropFileNoticeOnReload() {
  const state = window.history.state as { fileNotice?: unknown } | null;
  if (state?.fileNotice) window.history.replaceState({ ...state, fileNotice: undefined }, "");
}
