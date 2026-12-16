import { createFileRoute, Link } from "@tanstack/react-router";
import {
  ActivityIcon,
  FolderIcon,
  GlobeIcon,
  MailIcon,
  NotebookTextIcon,
  RocketIcon,
  UserRoundCogIcon,
  UsersRoundIcon,
} from "lucide-react";
import { useTranslation } from "react-i18next";
import { HomeScreen, type TourItem } from "@/features/shell/HomeScreen";
import { useSiteUrl } from "@/features/site/useSiteUrl";
import { buttonVariants } from "@/ui/button";

export const Route = createFileRoute("/app/")({ component: Home });

/** The template's tour of itself. A real product replaces it with its first place. */
function Home() {
  const { t } = useTranslation();
  const small = buttonVariants({ variant: "outline", size: "sm" });
  const siteUrl = useSiteUrl();
  const items: TourItem[] = [
    {
      id: "notes",
      icon: NotebookTextIcon,
      title: t("tour.notes.title"),
      body: t("tour.notes.body"),
      skills: ["hub-backend", "hub-frontend"],
      action: (
        <Link to="/app/notes" className={buttonVariants({ size: "sm" })}>
          {t("tour.notes.action")}
        </Link>
      ),
    },
    {
      id: "organizations",
      icon: UsersRoundIcon,
      title: t("tour.organizations.title"),
      body: t("tour.organizations.body"),
      skills: ["hub-backend", "hub-frontend"],
      action: (
        <Link to="/app/organizations" className={small}>
          {t("tour.organizations.action")}
        </Link>
      ),
    },
    {
      id: "files",
      icon: FolderIcon,
      title: t("tour.files.title"),
      body: t("tour.files.body"),
      skills: ["hub-backend", "hub-frontend"],
      action: (
        <Link to="/app/files" className={small}>
          {t("tour.files.action")}
        </Link>
      ),
    },
    // Only when the project has a public site (--kind site).
    ...(siteUrl
      ? [
          {
            id: "site",
            icon: GlobeIcon,
            title: t("tour.site.title"),
            body: t("tour.site.body"),
            skills: ["hub-backend", "hub-frontend"],
            action: (
              <a href={siteUrl} className={small}>
                {t("tour.site.action")}
              </a>
            ),
          },
        ]
      : []),
    {
      id: "account",
      icon: UserRoundCogIcon,
      title: t("tour.account.title"),
      body: t("tour.account.body"),
      skills: ["hub-frontend", "hub-backend"],
    },
    {
      id: "health",
      icon: ActivityIcon,
      title: t("tour.health.title"),
      body: t("tour.health.body"),
      skills: ["hub-backend", "hub-devops"],
      action: (
        <a href="/health" target="_blank" rel="noreferrer" className={small}>
          {t("tour.health.action")}
        </a>
      ),
    },
    ...(import.meta.env.DEV
      ? [
          {
            id: "mail",
            icon: MailIcon,
            title: t("tour.mail.title"),
            body: t("tour.mail.body"),
            skills: ["hub-backend"],
            action: (
              <a href="http://localhost:8025" target="_blank" rel="noreferrer" className={small}>
                {t("tour.mail.action")}
              </a>
            ),
          },
        ]
      : []),
    {
      id: "ship",
      icon: RocketIcon,
      title: t("tour.ship.title"),
      body: t("tour.ship.body"),
      skills: ["hub-devops"],
    },
  ];
  return <HomeScreen items={items} />;
}
