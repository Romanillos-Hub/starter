import { createFileRoute, useNavigate } from "@tanstack/react-router";
import { MembersScreen } from "@/features/organizations/MembersScreen";

export const Route = createFileRoute("/app/organizations/$id/members")({
  staticData: { crumb: "members.title" },
  component: Members,
});

function Members() {
  const { id } = Route.useParams();
  const navigate = useNavigate();
  return (
    <MembersScreen
      id={id}
      onLeft={(name) =>
        navigate({
          to: "/app/organizations",
          state: (state) => ({ ...state, organizationNotice: { kind: "left", name } }),
        })
      }
    />
  );
}
