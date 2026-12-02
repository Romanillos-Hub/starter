import { createFileRoute, Link } from "@tanstack/react-router";
import { useTranslation } from "react-i18next";
import { useSession } from "@/api";
import { LandingScreen } from "@/features/landing/LandingScreen";
import { buttonVariants } from "@/ui/button";

// The public front door: outside /app, so no session is needed to see it.
export const Route = createFileRoute("/")({ component: Landing });

function Landing() {
  const { t } = useTranslation();
  const signedIn = useSession().status === "authenticated";
  return (
    <LandingScreen
      action={
        signedIn ? (
          <Link to="/app" className={buttonVariants()}>
            {t("landing.openApp")}
          </Link>
        ) : (
          <Link to="/login" className={buttonVariants()}>
            {t("landing.signIn")}
          </Link>
        )
      }
    />
  );
}
