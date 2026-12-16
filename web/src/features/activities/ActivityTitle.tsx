import { useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { activityQuery } from "./queries";

/** The activity's title as a breadcrumb. */
export function ActivityTitle({ id }: { id: string }) {
  const { t } = useTranslation();
  const activity = useQuery({ ...activityQuery(id), retry: false });
  return <>{activity.data?.title ?? t("activities.notFound.crumb")}</>;
}
