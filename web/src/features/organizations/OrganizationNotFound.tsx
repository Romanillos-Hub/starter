import { Link } from "@tanstack/react-router";
import { useTranslation } from "react-i18next";
import { buttonVariants } from "@/ui/button";
import { PageMessage } from "@/ui/page-message";

/** One that does not exist and one of others look the same: the API answers 404 for both. */
export function OrganizationNotFound() {
  const { t } = useTranslation();
  return (
    <PageMessage
      size="region"
      title={t("organizations.notFound.title")}
      action={
        <Link to="/app/organizations" className={buttonVariants()}>
          {t("organizations.notFound.back")}
        </Link>
      }
    >
      {t("organizations.notFound.body")}
    </PageMessage>
  );
}
