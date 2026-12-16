import { useSuspenseQuery } from "@tanstack/react-query";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { ActivityForm } from "./ActivityForm";
import { activityQuery, useEditActivity } from "./queries";

/** The route has loaded the activity, so it is there. */
export function EditActivityScreen({
  id,
  cancel,
  onEdited,
}: {
  id: string;
  cancel: ReactNode;
  onEdited: (title: string) => Promise<void>;
}) {
  const { t } = useTranslation();
  const { data: activity } = useSuspenseQuery(activityQuery(id));
  const edit = useEditActivity(id);
  return (
    <>
      <h1 className="font-display text-2xl leading-tight font-bold tracking-display break-words">
        {t("activities.editTitle", { title: activity.title })}
      </h1>
      <ActivityForm
        organization={activity.organizationId}
        initial={{ ...activity, leader: activity.leaderId }}
        submitLabel={t("activities.form.save")}
        cancel={cancel}
        onSubmit={async (_, changed) => {
          const saved = await edit.mutateAsync(changed);
          await onEdited(saved.title);
        }}
      />
    </>
  );
}
