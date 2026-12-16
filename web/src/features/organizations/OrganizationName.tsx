import { useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { organizationQuery } from "@/api/organizations";

/** The organization's name as a breadcrumb: follows changes, and says what it is until it is known. */
export function OrganizationName({ id }: { id: string }) {
  const { t } = useTranslation();
  const organization = useQuery({ ...organizationQuery(id), retry: false });
  return <>{organization.data?.name ?? t("organizations.notFound.crumb")}</>;
}
