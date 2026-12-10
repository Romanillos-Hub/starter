// kind:site:begin
import { createFileRoute, redirect } from "@tanstack/react-router";

// The public site (site/ and crates/port/src/site, on SITE_URL) is the front door. The app's own
// "/" goes straight in: /app sends a stranger to the login first, and the
// login's brand leads back to the site.
export const Route = createFileRoute("/")({
  beforeLoad: () => {
    throw redirect({ to: "/app" });
  },
});
// kind:site:end
// kind:app:enable import { createFileRoute } from "@tanstack/react-router";
// kind:app:enable import { Landing } from "@/features/landing/LandingRoute";
// kind:app:enable // The public front door: outside /app, so no session is needed to see it.
// kind:app:enable export const Route = createFileRoute("/")({ component: Landing });
