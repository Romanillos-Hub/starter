import { useQuery } from "@tanstack/react-query";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Skeleton } from "@/ui/skeleton";
import { NoteForm } from "./NoteForm";
import { NoteLoadFailed } from "./NoteScreen";
import { noteQuery, useEditNote } from "./queries";

export function EditNoteScreen({
  id,
  cancel,
  onEdited,
}: {
  id: string;
  cancel: ReactNode;
  /** Resolves when the edited note is on screen. */
  onEdited: (title: string) => Promise<void>;
}) {
  const { t } = useTranslation();
  const note = useQuery(noteQuery(id));
  const edit = useEditNote(id);

  if (note.isPending) return <Skeleton className="h-64" />;
  if (note.isError) return <NoteLoadFailed error={note.error} onRetry={() => note.refetch()} />;
  return (
    <>
      <h1 className="font-display text-2xl leading-tight font-bold tracking-display break-words">
        {t("notes.editTitle", { title: note.data.title })}
      </h1>
      <NoteForm
        initial={{ title: note.data.title, body: note.data.body }}
        submitLabel={t("notes.form.save")}
        cancel={cancel}
        onSubmit={async (values) => {
          await edit.mutateAsync(values);
          await onEdited(values.title);
        }}
      />
    </>
  );
}
