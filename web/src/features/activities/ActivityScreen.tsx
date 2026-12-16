import { useQuery, useSuspenseQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { PencilIcon } from "lucide-react";
import { useTranslation } from "react-i18next";
import { organizationQuery } from "@/api/organizations";
import { errorMessage } from "@/i18n";
import { Alert, AlertDescription, AlertTitle } from "@/ui/alert";
import { Button, buttonVariants } from "@/ui/button";
import { ActivityNoticeAlert } from "./ActivityNotice";
import { CancelActivityDialog } from "./CancelActivityDialog";
import { activityQuery, usePublishActivity } from "./queries";
import { SignUpPanel } from "./SignUpPanel";
import { StateBadge } from "./StateBadge";
import { useWhen } from "./useWhen";

/** One activity: what, when, who leads it, my place, and what a manager can do. */
export function ActivityScreen({ id }: { id: string }) {
  const { t } = useTranslation();
  const when = useWhen();
  const { data: activity } = useSuspenseQuery(activityQuery(id));
  const organization = useQuery(organizationQuery(activity.organizationId));
  const publish = usePublishActivity(id);
  const manages = organization.data?.role === "manager";

  return (
    <article className="flex flex-col gap-6">
      <ActivityNoticeAlert state={activity.state} />
      {activity.state === "cancelled" && (
        <Alert tone="danger">
          <AlertTitle>{t("activities.cancelledTitle")}</AlertTitle>
          <AlertDescription className="break-words">{activity.cancellationReason}</AlertDescription>
        </Alert>
      )}
      <header className="flex flex-col gap-3">
        <div className="flex flex-wrap items-center gap-3">
          <h1 className="font-display text-2xl leading-tight font-bold tracking-display break-words">
            {activity.title}
          </h1>
          <StateBadge state={activity.state} />
        </div>
        <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 text-sm">
          <dt className="text-text-muted">{t("activities.details.organization")}</dt>
          <dd className="min-w-0 break-words">
            <Link
              to="/app/organizations/$id"
              params={{ id: activity.organizationId }}
              className="text-link underline underline-offset-4"
            >
              {organization.data?.name ?? t("organizations.notFound.crumb")}
            </Link>
          </dd>
          <dt className="text-text-muted">{t("activities.details.when")}</dt>
          <dd>{when(activity)}</dd>
          <dt className="text-text-muted">{t("activities.details.leader")}</dt>
          <dd className="min-w-0 break-all">{activity.leader?.email ?? t("activities.nobody")}</dd>
        </dl>
        {manages && activity.state !== "cancelled" && (
          <div className="flex flex-wrap gap-2">
            {activity.state === "draft" && (
              <Button pending={publish.isPending} onClick={() => publish.mutate()}>
                {t("activities.publish")}
              </Button>
            )}
            <Link
              to="/app/activities/$id/edit"
              params={{ id }}
              className={buttonVariants({ variant: "outline" })}
            >
              <PencilIcon aria-hidden="true" />
              {t("activities.edit")}
            </Link>
            <CancelActivityDialog id={id} title={activity.title} />
          </div>
        )}
        {publish.isError && (
          <Alert tone="danger">
            <AlertDescription>{errorMessage(publish.error)}</AlertDescription>
          </Alert>
        )}
      </header>
      {activity.state === "draft" ? (
        <p className="text-sm text-text-muted">{t("activities.draftHelp")}</p>
      ) : (
        <SignUpPanel activity={activity} manages={manages} />
      )}
    </article>
  );
}
