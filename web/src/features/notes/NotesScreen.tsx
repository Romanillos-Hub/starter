import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { PlusIcon } from "lucide-react";
import { useTranslation } from "react-i18next";
import { errorMessage } from "@/i18n";
import { formatDateTime } from "@/lib/format";
import { Alert, AlertDescription, AlertTitle } from "@/ui/alert";
import { Button, buttonVariants } from "@/ui/button";
import { Skeleton } from "@/ui/skeleton";
import { NoteNoticeAlert } from "./NoteNotice";
import { type Note, notesQuery } from "./queries";

/** The list: loading, failed, empty and present. */
export function NotesScreen() {
  const { t } = useTranslation();
  const notes = useQuery(notesQuery);
  const newNote = (
    <Link to="/app/notes/new" className={buttonVariants()}>
      <PlusIcon aria-hidden="true" />
      {t("notes.new")}
    </Link>
  );

  return (
    <>
      <div className="flex flex-wrap items-center justify-between gap-4">
        <h1 className="font-display text-2xl leading-tight font-bold tracking-display">{t("notes.title")}</h1>
        {notes.isSuccess && notes.data.length > 0 && newNote}
      </div>
      <NoteNoticeAlert />
      <section aria-label={t("notes.title")} aria-busy={notes.isPending}>
        {notes.isPending && (
          <div className="flex flex-col gap-2">
            <span className="sr-only" role="status">
              {t("notes.loading")}
            </span>
            <Skeleton className="h-20" />
            <Skeleton className="h-20" />
            <Skeleton className="h-20" />
          </div>
        )}
        {notes.isError && (
          <Alert tone="danger">
            <AlertTitle>{t("notes.loadError")}</AlertTitle>
            <AlertDescription className="flex flex-col items-start gap-3">
              {errorMessage(notes.error)}
              <Button variant="outline" size="sm" onClick={() => notes.refetch()}>
                {t("common.retry")}
              </Button>
            </AlertDescription>
          </Alert>
        )}
        {notes.isSuccess && notes.data.length === 0 && (
          <div className="flex flex-col items-center gap-4 rounded-lg border border-dashed border-border-strong p-8 text-center">
            <div>
              <p className="font-medium">{t("notes.empty.title")}</p>
              <p className="text-sm text-text-muted">{t("notes.empty.body")}</p>
            </div>
            {newNote}
          </div>
        )}
        {notes.isSuccess && notes.data.length > 0 && (
          <ul className="flex flex-col gap-2">
            {notes.data.map((note) => (
              <NoteRow key={note.id} note={note} />
            ))}
          </ul>
        )}
      </section>
    </>
  );
}

function NoteRow({ note }: { note: Note }) {
  const { t, i18n } = useTranslation();
  return (
    <li>
      <Link
        to="/app/notes/$id"
        params={{ id: note.id }}
        className="flex min-w-0 flex-col gap-1 rounded-lg border bg-surface px-4 py-3 transition-colors duration-fast hover:border-border-strong focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus"
      >
        <span className="truncate font-medium">{note.title}</span>
        {note.body && <span className="line-clamp-2 text-sm break-words text-text-muted">{note.body}</span>}
        <span className="text-xs text-text-muted">
          {t("notes.updated", { date: formatDateTime(note.updatedAt, i18n.language) })}
        </span>
      </Link>
    </li>
  );
}
