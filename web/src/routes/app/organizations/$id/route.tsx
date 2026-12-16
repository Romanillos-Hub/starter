import { createFileRoute, notFound } from "@tanstack/react-router";
import { isApiError } from "@/api";
import { organizationQuery } from "@/api/organizations";
import { OrganizationName } from "@/features/organizations/OrganizationName";
import { OrganizationNotFound } from "@/features/organizations/OrganizationNotFound";
import { isId } from "@/lib/prefixed-id";

// Loads the organization once for its pages. See notes/$id/route.tsx.
export const Route = createFileRoute("/app/organizations/$id")({
  loader: async ({ context: { queryClient }, params: { id } }) => {
    if (!isId("org", id)) throw notFound();
    try {
      await queryClient.ensureQueryData(organizationQuery(id));
    } catch (error) {
      if (isApiError(error) && error.status === 404) throw notFound();
      throw error;
    }
  },
  staticData: { crumb: ({ params }) => <OrganizationName id={params.id ?? ""} /> },
  notFoundComponent: OrganizationNotFound,
});
