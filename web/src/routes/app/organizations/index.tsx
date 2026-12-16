import { createFileRoute } from "@tanstack/react-router";
import { OrganizationsScreen } from "@/features/organizations/OrganizationsScreen";

export const Route = createFileRoute("/app/organizations/")({ component: OrganizationsScreen });
