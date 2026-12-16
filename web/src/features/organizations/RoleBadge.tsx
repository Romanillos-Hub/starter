import { useTranslation } from "react-i18next";
import type { Membership } from "@/api/organizations";
import { Badge } from "@/ui/badge";

export function RoleBadge({ role }: { role: Membership["role"] }) {
  const { t } = useTranslation();
  return <Badge tone={role === "manager" ? "accent" : "neutral"}>{t(`members.roles.${role}`)}</Badge>;
}
