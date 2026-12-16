import { useSuspenseQuery } from "@tanstack/react-query";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { organizationQuery } from "@/api/organizations";
import { NameForm } from "./NameForm";
import { useRenameOrganization } from "./queries";

/** The route has loaded the organization, so it is there. */
export function RenameOrganizationScreen({
  id,
  cancel,
  onRenamed,
}: {
  id: string;
  cancel: ReactNode;
  onRenamed: (name: string) => Promise<void>;
}) {
  const { t } = useTranslation();
  const { data: organization } = useSuspenseQuery(organizationQuery(id));
  const rename = useRenameOrganization(id);
  return (
    <>
      <h1 className="font-display text-2xl leading-tight font-bold tracking-display break-words">
        {t("organizations.rename")}
      </h1>
      <NameForm
        initial={organization.name}
        submitLabel={t("organizations.form.save")}
        cancel={cancel}
        onSubmit={async (name) => {
          const saved = await rename.mutateAsync(name);
          await onRenamed(saved.name);
        }}
      />
    </>
  );
}
