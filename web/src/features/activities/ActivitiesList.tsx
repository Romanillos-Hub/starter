import { keepPreviousData, useInfiniteQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { PlusIcon } from "lucide-react";
import { useId } from "react";
import { useTranslation } from "react-i18next";
import { errorMessage } from "@/i18n";
import { useListTexts } from "@/i18n/list-texts";
import { buttonVariants } from "@/ui/button";
import { Field, FieldLabel } from "@/ui/field";
import { NativeSelect } from "@/ui/native-select";
import { PagedList } from "@/ui/paged-list";
import { type ActivitySearch, activitiesQuery, SORTS, STATES } from "./queries";
import { StateBadge } from "./StateBadge";
import { useWhen } from "./useWhen";

/**
 * What an organization plans. The order and the filter are the server's
 * work (`sort`, `filter[state]`): the browser only has the pages it asked
 * for, so it could not order the whole list.
 */
export function ActivitiesList({
  organization,
  manages,
  search,
  onSearch,
}: {
  organization: string;
  manages: boolean;
  search: ActivitySearch;
  onSearch: (search: ActivitySearch) => void;
}) {
  const { t } = useTranslation();
  const id = useId();
  const when = useWhen();
  const texts = useListTexts("activities");
  // While another order is on its way, the rows on screen stay.
  const activities = useInfiniteQuery({
    ...activitiesQuery(organization, search),
    placeholderData: keepPreviousData,
  });
  const plan = manages && (
    <Link
      to="/app/organizations/$id/activities/new"
      params={{ id: organization }}
      className={buttonVariants()}
    >
      <PlusIcon aria-hidden="true" />
      {t("activities.new")}
    </Link>
  );
  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <h2 className="font-display text-xl leading-tight font-bold">{t("activities.title")}</h2>
        {plan}
      </div>
      <div className="grid gap-4 sm:grid-cols-2">
        <Field>
          <FieldLabel htmlFor={`${id}-sort`}>{t("activities.sort.label")}</FieldLabel>
          <NativeSelect
            id={`${id}-sort`}
            value={search.sort ?? "startsAt"}
            onChange={(event) =>
              onSearch({ ...search, sort: SORTS.find((sort) => sort === event.target.value) })
            }
          >
            <option value="startsAt">{t("activities.sort.soonest")}</option>
            <option value="-startsAt">{t("activities.sort.latest")}</option>
            <option value="title">{t("activities.sort.az")}</option>
            <option value="-title">{t("activities.sort.za")}</option>
          </NativeSelect>
        </Field>
        <Field>
          <FieldLabel htmlFor={`${id}-state`}>{t("activities.filter.label")}</FieldLabel>
          <NativeSelect
            id={`${id}-state`}
            value={search.state ?? ""}
            onChange={(event) =>
              onSearch({ ...search, state: STATES.find((state) => state === event.target.value) })
            }
          >
            <option value="">{t("activities.filter.all")}</option>
            {STATES.filter((state) => manages || state !== "draft").map((state) => (
              <option key={state} value={state}>
                {t(`activities.states.${state}`)}
              </option>
            ))}
          </NativeSelect>
        </Field>
      </div>
      <PagedList
        label={t("activities.title")}
        query={activities}
        error={errorMessage(activities.error)}
        texts={texts}
        empty={
          <div>
            <p className="font-medium">{t("activities.empty.title")}</p>
            <p className="text-sm text-text-muted">
              {t(
                search.state
                  ? "activities.empty.filtered"
                  : manages
                    ? "activities.empty.manager"
                    : "activities.empty.member",
              )}
            </p>
          </div>
        }
      >
        {(activity) => (
          <li key={activity.id}>
            <Link
              to="/app/activities/$id"
              params={{ id: activity.id }}
              className="flex min-w-0 flex-col gap-1 rounded-lg border bg-surface px-4 py-3 transition-colors duration-fast hover:border-border-strong focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus"
            >
              <span className="flex items-center justify-between gap-3">
                <span className="truncate font-medium">{activity.title}</span>
                <StateBadge state={activity.state} />
              </span>
              <span className="text-sm text-text-muted">{when(activity)}</span>
              <span className="text-xs text-text-muted">
                {t("activities.placesTaken", { taken: activity.placesTaken, places: activity.places })}
              </span>
            </Link>
          </li>
        )}
      </PagedList>
    </div>
  );
}
