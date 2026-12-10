import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { BrandSymbol } from "@/ui/brand-mark.gen";

/**
 * The app's front door, outside the session: what this is, honestly, and the
 * way in. Not for search engines (index.html says noindex): a project's
 * public website, when it has one, is rendered by the server on its own
 * domain (site/ and crates/port/src/site, hub-backend references/public-site.md).
 */
export function LandingScreen({ action }: { action: ReactNode }) {
  const { t } = useTranslation();
  return (
    <div className="flex min-h-dvh flex-col">
      <header className="px-4 py-6 sm:px-8">
        <span className="inline-flex items-center gap-2 font-display text-lg font-bold tracking-display">
          <BrandSymbol className="size-8 text-primary [--rh-star:var(--color-accent)]" />
          {t("app.name")}
        </span>
      </header>
      <main className="flex flex-1 items-center px-4 sm:px-8">
        <div className="mx-auto flex w-full max-w-xl flex-col items-start gap-6 py-16">
          <BrandSymbol className="size-20 text-primary [--rh-star:var(--color-accent)]" />
          <h1 className="font-display text-3xl leading-tight font-bold tracking-display">
            {t("landing.title")}
          </h1>
          <p className="text-lg text-text-muted">{t("landing.body")}</p>
          {action}
        </div>
      </main>
      <footer className="px-4 py-6 text-sm text-text-muted sm:px-8">{t("landing.madeIn")}</footer>
    </div>
  );
}
