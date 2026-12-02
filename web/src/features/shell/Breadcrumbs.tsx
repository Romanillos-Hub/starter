import { Link, useMatches } from "@tanstack/react-router";
import { Fragment } from "react";
import { useTranslation } from "react-i18next";
import {
  Breadcrumb,
  BreadcrumbItem,
  BreadcrumbLink,
  BreadcrumbList,
  BreadcrumbPage,
  BreadcrumbSeparator,
} from "@/ui/breadcrumb";

/**
 * Where the person is, from the routes that matched: every route with a
 * `staticData.crumb` adds one step. A crumb is a catalogue key, or a
 * component for names that come from data (a note's title). On a small
 * screen only the last two steps are shown.
 */
export function Breadcrumbs({ className }: { className?: string }) {
  const { t } = useTranslation();
  const crumbs = useMatches({
    select: (matches) =>
      matches
        .filter((match) => match.staticData.crumb)
        .map((match) => ({
          id: match.id,
          pathname: match.pathname,
          params: match.params,
          crumb: match.staticData.crumb,
        })),
  });
  if (crumbs.length === 0) return <div className={className} />;

  return (
    <Breadcrumb label={t("shell.breadcrumb")} className={className}>
      <BreadcrumbList>
        {crumbs.map(({ id, pathname, params, crumb }, index) => {
          const Crumb = crumb as Exclude<typeof crumb, string | undefined>;
          const label =
            typeof crumb === "string" ? t(crumb as "shell.home") : <Crumb params={params as never} />;
          const last = index === crumbs.length - 1;
          const small = (i: number) => (i < crumbs.length - 2 ? "hidden sm:inline-flex" : "");
          const hidden = small(index);
          return (
            <Fragment key={id}>
              {index > 0 && <BreadcrumbSeparator className={small(index - 1)} />}
              <BreadcrumbItem className={hidden}>
                {last ? (
                  <BreadcrumbPage>{label}</BreadcrumbPage>
                ) : (
                  <BreadcrumbLink render={<Link to={pathname} />}>{label}</BreadcrumbLink>
                )}
              </BreadcrumbItem>
            </Fragment>
          );
        })}
      </BreadcrumbList>
    </Breadcrumb>
  );
}
