import { Link } from "@tanstack/react-router";
import { useTranslation } from "react-i18next";
import { useSession } from "@/api";
import { buttonVariants } from "@/ui/button";
import { LandingScreen } from "./LandingScreen";

/** The front door with its one action: in, or back in when signed in. */
export function Landing() {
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
