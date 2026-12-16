import { useTranslation } from "react-i18next";
import { formatDateTime } from "@/lib/format";
import type { Activity } from "./queries";

/** "3 may 2027, 10:00" and, when it is known, until when. */
export function useWhen() {
  const { t, i18n } = useTranslation();
  return ({ startsAt, endsAt }: Pick<Activity, "startsAt" | "endsAt">) => {
    const from = formatDateTime(startsAt, i18n.language);
    return endsAt ? t("activities.fromTo", { from, to: formatDateTime(endsAt, i18n.language) }) : from;
  };
}
