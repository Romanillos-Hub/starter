import { useSuspenseQuery } from "@tanstack/react-query";
import { createFileRoute } from "@tanstack/react-router";
import { organizationQuery } from "@/api/organizations";
import { ActivitiesList } from "@/features/activities/ActivitiesList";
import { type ActivitySearch, SORTS, STATES } from "@/features/activities/queries";
import { OrganizationScreen } from "@/features/organizations/OrganizationScreen";

// The order and the filter live in the address: they survive a reload and
// can be shared. A value nobody offers is dropped, not an error.
export const Route = createFileRoute("/app/organizations/$id/")({
  validateSearch: (search: Record<string, unknown>): ActivitySearch => {
    const sort = SORTS.find((one) => one === search.sort);
    const state = STATES.find((one) => one === search.state);
    return { ...(sort && { sort }), ...(state && { state }) };
  },
  component: Organization,
});

// Where the two features meet: an organization, and what it plans.
function Organization() {
  const { id } = Route.useParams();
  const search = Route.useSearch();
  const navigate = Route.useNavigate();
  const { data: organization } = useSuspenseQuery(organizationQuery(id));
  return (
    <OrganizationScreen id={id}>
      <ActivitiesList
        organization={id}
        manages={organization.role === "manager"}
        search={search}
        onSearch={(next) => void navigate({ search: next, replace: true })}
      />
    </OrganizationScreen>
  );
}
