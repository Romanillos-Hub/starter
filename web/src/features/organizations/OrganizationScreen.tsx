import { useSuspenseQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { PencilIcon, UsersIcon } from "lucide-react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { organizationQuery } from "@/api/organizations";
import { buttonVariants } from "@/ui/button";
import { OrganizationNoticeAlert } from "./OrganizationNotice";
import { RoleBadge } from "./RoleBadge";

/** One organization: what it is called, who is in it, and (`children`) what it plans. */
export function OrganizationScreen({ id, children }: { id: string; children: ReactNode }) {
  const { t } = useTranslation();
  const { data: organization } = useSuspenseQuery(organizationQuery(id));
  const button = buttonVariants({ variant: "outline" });
  return (
    <>
      <OrganizationNoticeAlert />
      <header className="flex flex-col gap-3">
        <div className="flex flex-wrap items-center gap-3">
          <h1 className="font-display text-2xl leading-tight font-bold tracking-display break-words">
            {organization.name}
          </h1>
          <RoleBadge role={organization.role} />
        </div>
        <div className="flex flex-wrap gap-2">
          <Link to="/app/organizations/$id/members" params={{ id }} className={button}>
            <UsersIcon aria-hidden="true" />
            {t("members.title")}
          </Link>
          {organization.role === "manager" && (
            <Link to="/app/organizations/$id/edit" params={{ id }} className={button}>
              <PencilIcon aria-hidden="true" />
              {t("organizations.rename")}
            </Link>
          )}
        </div>
      </header>
      {children}
    </>
  );
}
