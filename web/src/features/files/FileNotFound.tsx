import { Link } from "@tanstack/react-router";
import { useTranslation } from "react-i18next";
import { buttonVariants } from "@/ui/button";
import { PageMessage } from "@/ui/page-message";

/** A file that does not exist (or is not this person's: the API answers 404 for both), inside the shell. */
export function FileNotFound() {
  const { t } = useTranslation();
  return (
    <PageMessage
      size="region"
      title={t("files.notFound.title")}
      action={
        <Link to="/app/files" className={buttonVariants()}>
          {t("files.notFound.back")}
        </Link>
      }
    >
      {t("files.notFound.body")}
    </PageMessage>
  );
}
