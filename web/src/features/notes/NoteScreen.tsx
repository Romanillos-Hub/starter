import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { PencilIcon } from "lucide-react";
import { useTranslation } from "react-i18next";
import { isApiError } from "@/api";
import { errorMessage } from "@/i18n";
import { formatDateTime } from "@/lib/format";
import { Alert, AlertDescription, AlertTitle } from "@/ui/alert";
import { Button, buttonVariants } from "@/ui/button";
import { Skeleton } from "@/ui/skeleton";
import { DeleteNoteDialog } from "./DeleteNoteDialog";
import { NoteNotFound } from "./NoteNotFound";
import { NoteNoticeAlert } from "./NoteNotice";
import { noteQuery } from "./queries";

/** One note: its text, when it was written and edited, and what can be done with it. */
export function NoteScreen({ id, onDeleted }: { id: string; onDeleted: (title: string) => Promise<void> }) {
  const { t, i18n } = useTranslation();
  const note = useQuery(noteQuery(id));

  if (note.isPending) return <Skeleton className="h-64" />;
  if (note.isError) return <NoteLoadFailed error={note.error} onRetry={() => note.refetch()} />;
  const { title, body, createdAt, updatedAt } = note.data;
  return (
    <article className="flex flex-col gap-6">
      <NoteNoticeAlert />
      <header className="flex flex-col gap-3">
        <h1 className="font-display text-2xl leading-tight font-bold tracking-display break-words">
          {title}
        </h1>
        <p className="flex flex-wrap gap-x-4 text-sm text-text-muted">
          <span>{t("notes.created", { date: formatDateTime(createdAt, i18n.language) })}</span>
          {updatedAt !== createdAt && (
            <span>{t("notes.updated", { date: formatDateTime(updatedAt, i18n.language) })}</span>
          )}
        </p>
        <div className="flex flex-wrap gap-2">
          <Link to="/app/notes/$id/edit" params={{ id }} className={buttonVariants({ variant: "outline" })}>
            <PencilIcon aria-hidden="true" />
            {t("notes.edit")}
          </Link>
          <DeleteNoteDialog id={id} title={title} onDeleted={onDeleted} />
        </div>
      </header>
      {body ? (
        <div className="rounded-lg border bg-surface p-6 break-words whitespace-pre-wrap">{body}</div>
      ) : (
        <p className="text-text-muted">{t("notes.noBody")}</p>
      )}
    </article>
  );
}

/** A note that could not be loaded: not found in the shell, or a failure with retry. */
export function NoteLoadFailed({ error, onRetry }: { error: unknown; onRetry: () => void }) {
  const { t } = useTranslation();
  if (isApiError(error) && error.status === 404) return <NoteNotFound />;
  return (
    <Alert tone="danger">
      <AlertTitle>{t("failed.title")}</AlertTitle>
      <AlertDescription className="flex flex-col items-start gap-3">
        {errorMessage(error)}
        <Button variant="outline" size="sm" onClick={onRetry}>
          {t("common.retry")}
        </Button>
      </AlertDescription>
    </Alert>
  );
}
