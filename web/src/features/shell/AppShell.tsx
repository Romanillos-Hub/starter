import { Link, useRouterState } from "@tanstack/react-router";
import { MenuIcon } from "lucide-react";
import { type ReactNode, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { BrandSymbol } from "@/ui/brand-mark.gen";
import { Button } from "@/ui/button";
import { Sheet, SheetContent, SheetHeader, SheetTitle, SheetTrigger } from "@/ui/sheet";
import { Breadcrumbs } from "./Breadcrumbs";
import { UserMenu } from "./UserMenu";

/**
 * The frame around every signed-in page: a sidebar with the product's
 * places (a sheet on small screens), and a top bar with where the person is
 * (breadcrumb) and who they are (user menu). `nav` is given by the route
 * that composes the app: the shell does not know which features exist.
 */
export function AppShell({ nav, children }: { nav: ReactNode; children: ReactNode }) {
  const { t } = useTranslation();
  const [menuOpen, setMenuOpen] = useState(false);
  const pathname = useRouterState({ select: (state) => state.location.pathname });
  // Following a link in the sheet closes it.
  // biome-ignore lint/correctness/useExhaustiveDependencies: runs on navigation, which is the point.
  useEffect(() => setMenuOpen(false), [pathname]);

  return (
    <div className="min-h-dvh md:grid md:grid-cols-[16rem_minmax(0,1fr)]">
      <aside className="hidden border-r bg-surface md:flex md:flex-col md:gap-6 md:p-4">
        <Brand />
        <nav aria-label={t("shell.navigation")}>{nav}</nav>
      </aside>
      <div className="flex min-w-0 flex-col">
        <header className="sticky top-0 z-40 border-b bg-surface">
          <div className="flex h-16 items-center gap-2 px-4 md:px-6">
            <Sheet open={menuOpen} onOpenChange={setMenuOpen}>
              <SheetTrigger
                render={<Button variant="ghost" size="icon" className="-ml-2 md:hidden" />}
                aria-label={t("shell.openMenu")}
              >
                <MenuIcon aria-hidden="true" />
              </SheetTrigger>
              <SheetContent side="left" closeLabel={t("common.close")}>
                <SheetHeader>
                  <SheetTitle render={<div />}>
                    <Brand />
                  </SheetTitle>
                </SheetHeader>
                <nav aria-label={t("shell.navigation")}>{nav}</nav>
              </SheetContent>
            </Sheet>
            <Breadcrumbs className="flex-1" />
            <UserMenu />
          </div>
        </header>
        <main className="mx-auto flex w-full max-w-3xl flex-col gap-6 px-4 py-8 md:px-6">{children}</main>
      </div>
    </div>
  );
}

function Brand() {
  const { t } = useTranslation();
  return (
    <Link
      to="/app"
      className="flex min-h-hit items-center gap-2 rounded-md px-2 font-display text-lg font-bold tracking-display focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus"
    >
      <BrandSymbol className="size-7 text-primary [--rh-star:var(--color-accent)]" />
      {t("app.name")}
    </Link>
  );
}
