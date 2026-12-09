import { useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { fileQuery } from "./queries";

/** The file's name as a breadcrumb: follows a replace, and says "Archivo" until it is known. */
export function FileTitle({ id }: { id: string }) {
  const { t } = useTranslation();
  const file = useQuery({ ...fileQuery(id), retry: false });
  return <>{file.data?.name ?? t("files.notFound.crumb")}</>;
}
