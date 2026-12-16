import { useInfiniteQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { PlusIcon } from "lucide-react";
import { useTranslation } from "react-i18next";
import { errorMessage } from "@/i18n";
import { useListTexts } from "@/i18n/list-texts";
import { buttonVariants } from "@/ui/button";
import { PagedList } from "@/ui/paged-list";
import { OrganizationNoticeAlert } from "./OrganizationNotice";
import { organizationsQuery } from "./queries";
import { RoleBadge } from "./RoleBadge";

export function OrganizationsScreen() {
  const { t } = useTranslation();
  const texts = useListTexts("organizations");
  const organizations = useInfiniteQuery(organizationsQuery);
  const register = (
    <Link to="/app/organizations/new" className={buttonVariants()}>
      <PlusIcon aria-hidden="true" />
      {t("organizations.new")}
    </Link>
  );
  return (
    <>
      <div className="flex flex-wrap items-center justify-between gap-4">
        <h1 className="font-display text-2xl leading-tight font-bold tracking-display break-words">
          {t("organizations.title")}
        </h1>
        {!!organizations.data?.length && register}
      </div>
      <OrganizationNoticeAlert />
      <PagedList
        label={t("organizations.title")}
        query={organizations}
        error={errorMessage(organizations.error)}
        texts={texts}
        empty={
          <>
            <div>
              <p className="font-medium">{t("organizations.empty.title")}</p>
              <p className="text-sm text-text-muted">{t("organizations.empty.body")}</p>
            </div>
            {register}
          </>
        }
      >
        {({ id, name, role }) => (
          <li key={id}>
            <Link
              to="/app/organizations/$id"
              params={{ id }}
              className="flex min-w-0 items-center justify-between gap-3 rounded-lg border bg-surface px-4 py-3 transition-colors duration-fast hover:border-border-strong focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus"
            >
              <span className="truncate font-medium">{name}</span>
              <RoleBadge role={role} />
            </Link>
          </li>
        )}
      </PagedList>
    </>
  );
}
