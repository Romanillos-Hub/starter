import { useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { noteQuery } from "./queries";

/** The note's title as a breadcrumb: follows edits, and says "Nota" until it is known. */
export function NoteTitle({ id }: { id: string }) {
  const { t } = useTranslation();
  const note = useQuery({ ...noteQuery(id), retry: false });
  return <>{note.data?.title ?? t("notes.notFound.crumb")}</>;
}
