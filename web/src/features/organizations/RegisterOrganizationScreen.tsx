import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { NameForm } from "./NameForm";
import { useRegisterOrganization } from "./queries";

export function RegisterOrganizationScreen({
  cancel,
  onRegistered,
}: {
  cancel: ReactNode;
  onRegistered: (id: string, name: string) => Promise<void>;
}) {
  const { t } = useTranslation();
  const register = useRegisterOrganization();
  return (
    <>
      <h1 className="font-display text-2xl leading-tight font-bold tracking-display break-words">
        {t("organizations.new")}
      </h1>
      <NameForm
        submitLabel={t("organizations.form.register")}
        cancel={cancel}
        onSubmit={async (name) => {
          const saved = await register.mutateAsync(name);
          await onRegistered(saved.id, saved.name);
        }}
      />
    </>
  );
}
