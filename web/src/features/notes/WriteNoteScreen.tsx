import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { newId } from "@/lib/prefixed-id";
import { NoteForm } from "./NoteForm";
import { useWriteNote } from "./queries";

/** A new note. The id is chosen here (`note_...`), as hub commands expect. */
export function WriteNoteScreen({
  cancel,
  onWritten,
}: {
  cancel: ReactNode;
  /** Resolves when the written note is on screen. */
  onWritten: (id: string, title: string) => Promise<void>;
}) {
  const { t } = useTranslation();
  const write = useWriteNote();
  return (
    <>
      <h1 className="font-display text-2xl leading-tight font-bold tracking-display">{t("notes.new")}</h1>
      <NoteForm
        submitLabel={t("notes.form.write")}
        cancel={cancel}
        onSubmit={async (note) => {
          // A new id on every attempt: one that already exists is never sent twice.
          const id = newId("note");
          await write.mutateAsync({ id, ...note });
          await onWritten(id, note.title);
        }}
      />
    </>
  );
}
