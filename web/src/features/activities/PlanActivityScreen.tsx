import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { ActivityForm } from "./ActivityForm";
import { usePlanActivity } from "./queries";

export function PlanActivityScreen({
  organization,
  cancel,
  onPlanned,
}: {
  organization: string;
  cancel: ReactNode;
  onPlanned: (id: string, title: string) => Promise<void>;
}) {
  const { t } = useTranslation();
  const plan = usePlanActivity(organization);
  return (
    <>
      <h1 className="font-display text-2xl leading-tight font-bold tracking-display break-words">
        {t("activities.new")}
      </h1>
      <ActivityForm
        organization={organization}
        submitLabel={t("activities.form.plan")}
        cancel={cancel}
        onSubmit={async (activity) => {
          const saved = await plan.mutateAsync(activity);
          await onPlanned(saved.id, saved.title);
        }}
      />
    </>
  );
}
