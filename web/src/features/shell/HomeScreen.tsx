import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";

/** The first page after signing in: a welcome and the way to the product's first place. */
export function HomeScreen({ actions }: { actions: ReactNode }) {
  const { t } = useTranslation();
  return (
    <section className="flex flex-col gap-4">
      <h1 className="font-display text-2xl leading-tight font-bold tracking-display">{t("home.title")}</h1>
      <p className="max-w-prose text-text-muted">{t("home.body")}</p>
      <div className="flex flex-wrap gap-2">{actions}</div>
    </section>
  );
}
