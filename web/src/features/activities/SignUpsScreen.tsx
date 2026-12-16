import { useInfiniteQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { useTranslation } from "react-i18next";
import { errorMessage } from "@/i18n";
import { useListTexts } from "@/i18n/list-texts";
import { Badge } from "@/ui/badge";
import { buttonVariants } from "@/ui/button";
import { PagedList } from "@/ui/paged-list";
import { mySignUpsQuery } from "./queries";
import { StateBadge } from "./StateBadge";
import { useWhen } from "./useWhen";

/** What I signed up for, in every organization. */
export function SignUpsScreen() {
  const { t } = useTranslation();
  const when = useWhen();
  const texts = useListTexts("signUps");
  const signUps = useInfiniteQuery(mySignUpsQuery);
  return (
    <>
      <h1 className="font-display text-2xl leading-tight font-bold tracking-display break-words">
        {t("signUps.title")}
      </h1>
      <PagedList
        label={t("signUps.title")}
        query={signUps}
        error={errorMessage(signUps.error)}
        texts={texts}
        empty={
          <>
            <div>
              <p className="font-medium">{t("signUps.empty.title")}</p>
              <p className="text-sm text-text-muted">{t("signUps.empty.body")}</p>
            </div>
            <Link to="/app/organizations" className={buttonVariants()}>
              {t("organizations.notFound.back")}
            </Link>
          </>
        }
      >
        {({ id, state, activity }) =>
          activity && (
            <li key={id}>
              <Link
                to="/app/activities/$id"
                params={{ id: activity.id }}
                className="flex min-w-0 flex-col gap-1 rounded-lg border bg-surface px-4 py-3 transition-colors duration-fast hover:border-border-strong focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus"
              >
                <span className="flex items-center justify-between gap-3">
                  <span className="truncate font-medium">{activity.title}</span>
                  {activity.state === "cancelled" ? (
                    <StateBadge state="cancelled" />
                  ) : (
                    <Badge tone={state === "confirmed" ? "success" : "neutral"}>
                      {t(`signUps.states.${state}`)}
                    </Badge>
                  )}
                </span>
                <span className="text-sm text-text-muted">{when(activity)}</span>
              </Link>
            </li>
          )
        }
      </PagedList>
    </>
  );
}
