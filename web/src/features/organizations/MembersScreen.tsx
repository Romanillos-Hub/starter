import { useInfiniteQuery, useSuspenseQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { useSession } from "@/api";
import { type Membership, membershipsQuery, organizationQuery } from "@/api/organizations";
import { errorMessage } from "@/i18n";
import { useListTexts } from "@/i18n/list-texts";
import { Button } from "@/ui/button";
import { PagedList } from "@/ui/paged-list";
import { AddMemberForm } from "./AddMemberForm";
import { useChangeRole } from "./queries";
import { RemoveMemberDialog } from "./RemoveMemberDialog";
import { RoleBadge } from "./RoleBadge";

export function MembersScreen({ id, onLeft }: { id: string; onLeft: (name: string) => Promise<void> }) {
  const { t } = useTranslation();
  const texts = useListTexts("members");
  const session = useSession();
  const { data: organization } = useSuspenseQuery(organizationQuery(id));
  const members = useInfiniteQuery(membershipsQuery(id));
  const manages = organization.role === "manager";
  const me = session.status === "authenticated" ? session.user.id : undefined;
  return (
    <>
      <h1 className="font-display text-2xl leading-tight font-bold tracking-display break-words">
        {t("members.titleOf", { name: organization.name })}
      </h1>
      {manages && <AddMemberForm organization={id} />}
      <PagedList
        label={t("members.title")}
        query={members}
        error={errorMessage(members.error)}
        texts={texts}
        empty={<p className="text-sm text-text-muted">{t("members.empty")}</p>}
      >
        {(membership) => (
          <MemberRow
            key={membership.id}
            membership={membership}
            self={membership.userId === me}
            manages={manages}
            onLeft={() => onLeft(organization.name)}
          />
        )}
      </PagedList>
    </>
  );
}

function MemberRow({
  membership,
  self,
  manages,
  onLeft,
}: {
  membership: Membership;
  self: boolean;
  manages: boolean;
  onLeft: () => Promise<void>;
}) {
  const { t } = useTranslation();
  const change = useChangeRole(membership);
  const other = membership.role === "manager" ? "member" : "manager";
  return (
    <li className="flex flex-col gap-2 rounded-lg border bg-surface px-4 py-3">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <span className="flex min-w-0 flex-wrap items-center gap-2">
          <span className="font-medium break-all">{membership.email}</span>
          {self && <span className="text-sm text-text-muted">{t("members.you")}</span>}
          <RoleBadge role={membership.role} />
        </span>
        <span className="flex flex-wrap gap-2">
          {manages && (
            <Button
              variant="outline"
              size="sm"
              pending={change.isPending}
              onClick={() => change.mutate(other)}
            >
              {t(`members.make.${other}`)}
            </Button>
          )}
          {(manages || self) && <RemoveMemberDialog membership={membership} self={self} onLeft={onLeft} />}
        </span>
      </div>
      {change.isError && (
        <p role="alert" className="text-sm font-medium text-danger">
          {errorMessage(change.error)}
        </p>
      )}
    </li>
  );
}
