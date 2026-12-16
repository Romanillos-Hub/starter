import { useTranslation } from "react-i18next";
import { Badge } from "@/ui/badge";
import type { ActivityState } from "./queries";

const TONES = { draft: "neutral", published: "success", cancelled: "danger" } as const;

export function StateBadge({ state }: { state: ActivityState }) {
  const { t } = useTranslation();
  return <Badge tone={TONES[state]}>{t(`activities.states.${state}`)}</Badge>;
}
