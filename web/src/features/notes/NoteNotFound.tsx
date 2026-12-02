import { Link } from "@tanstack/react-router";
import { useTranslation } from "react-i18next";
import { buttonVariants } from "@/ui/button";
import { PageMessage } from "@/ui/page-message";

/**
 * A note that does not exist, inside the shell: says what was not found and
 * offers the way back. The API answers 404 both for a note that never
 * existed and for someone else's, so the words cannot tell them apart either.
 */
export function NoteNotFound() {
  const { t } = useTranslation();
  return (
    <PageMessage
      size="region"
      title={t("notes.notFound.title")}
      action={
        <Link to="/app/notes" className={buttonVariants()}>
          {t("notes.notFound.back")}
        </Link>
      }
    >
      {t("notes.notFound.body")}
    </PageMessage>
  );
}
