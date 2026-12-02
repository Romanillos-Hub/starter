import { createFileRoute, Link } from "@tanstack/react-router";
import { useTranslation } from "react-i18next";
import { HomeScreen } from "@/features/shell/HomeScreen";
import { buttonVariants } from "@/ui/button";

export const Route = createFileRoute("/app/")({ component: Home });

function Home() {
  const { t } = useTranslation();
  return (
    <HomeScreen
      actions={
        <>
          <Link to="/app/notes" className={buttonVariants()}>
            {t("home.notes")}
          </Link>
          <Link to="/app/notes/new" className={buttonVariants({ variant: "outline" })}>
            {t("notes.new")}
          </Link>
        </>
      }
    />
  );
}
