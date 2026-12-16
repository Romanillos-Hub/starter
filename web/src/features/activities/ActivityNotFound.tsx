import { Link } from "@tanstack/react-router";
import { useTranslation } from "react-i18next";
import { buttonVariants } from "@/ui/button";
import { PageMessage } from "@/ui/page-message";

/** Also what a member sees for a draft: the API answers 404 for both. */
export function ActivityNotFound() {
  const { t } = useTranslation();
  return (
    <PageMessage
      size="region"
      title={t("activities.notFound.title")}
      action={
        <Link to="/app/organizations" className={buttonVariants()}>
          {t("organizations.notFound.back")}
        </Link>
      }
    >
      {t("activities.notFound.body")}
    </PageMessage>
  );
}
