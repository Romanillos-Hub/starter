import type { LucideIcon } from "lucide-react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Card, CardDescription, CardFooter, CardHeader, CardTitle } from "@/ui/card";

/** One thing the product already does, shown on the home page. */
export interface TourItem {
  id: string;
  icon: LucideIcon;
  title: string;
  body: string;
  /** The hub skills that explain it, e.g. ["hub-frontend"]. */
  skills: string[];
  /** A link or button to try it; optional. */
  action?: ReactNode;
}

/**
 * The first page after signing in: a welcome and a short tour of what is
 * already there, each item pointing at the skill that explains it. A real
 * product replaces the tour with its own first place.
 */
export function HomeScreen({ items }: { items: TourItem[] }) {
  const { t } = useTranslation();
  return (
    <section className="flex flex-col gap-6" aria-labelledby="home-title">
      <div className="flex flex-col gap-2">
        <h1 id="home-title" className="font-display text-2xl leading-tight font-bold tracking-display">
          {t("home.title")}
        </h1>
        <p className="max-w-prose text-text-muted">{t("home.body")}</p>
      </div>
      <ul className="grid gap-4 sm:grid-cols-2">
        {items.map(({ id, icon: Icon, title, body, skills, action }) => (
          <li key={id} className="flex">
            <Card className="w-full gap-3 p-5">
              <CardHeader className="flex-row items-start gap-3">
                <span className="flex size-9 shrink-0 items-center justify-center rounded-md bg-accent-subtle text-text">
                  <Icon aria-hidden="true" className="size-5" />
                </span>
                <div className="flex flex-col gap-1">
                  <CardTitle as="h2" className="text-base">
                    {title}
                  </CardTitle>
                  <CardDescription>{body}</CardDescription>
                </div>
              </CardHeader>
              <CardFooter className="mt-auto flex-wrap justify-between">
                <span className="text-xs text-text-muted">
                  {t("tour.skills", { skills: skills.join(" · ") })}
                </span>
                {action}
              </CardFooter>
            </Card>
          </li>
        ))}
      </ul>
    </section>
  );
}
