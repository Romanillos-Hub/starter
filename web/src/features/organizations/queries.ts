import { infiniteQueryOptions, useMutation, useQueryClient } from "@tanstack/react-query";
import { data, flatten, flattenPage, membershipsApi, organizationsApi } from "@/api";
import type { components } from "@/api/membership";
import {
  organizationKeys as keys,
  type Membership,
  type Organization,
  organizationQuery,
} from "@/api/organizations";
import { newId } from "@/lib/prefixed-id";

export type MemberInput = components["schemas"]["AddMemberDocument"]["data"]["attributes"];

/** The limit the API enforces (api/openapi/organization.yaml). */
export const NAME = { max: 100 } as const;

export const organizationsQuery = infiniteQueryOptions({
  queryKey: keys.list,
  queryFn: async ({ pageParam, signal }) =>
    flattenPage(
      await data(
        organizationsApi.GET("/organizations", { params: { query: { "page[after]": pageParam } }, signal }),
      ),
    ),
  initialPageParam: undefined as string | undefined,
  getNextPageParam: (page) => page.next,
  select: ({ pages }) => pages.flatMap((page) => page.items),
});

function useSaved() {
  const queryClient = useQueryClient();
  return (organization: Organization) => {
    queryClient.setQueryData(organizationQuery(organization.id).queryKey, organization);
    return queryClient.invalidateQueries({ queryKey: keys.list });
  };
}

export function useRegisterOrganization() {
  return useMutation({
    mutationFn: async (name: string) => {
      const id = newId("org");
      const body = { data: { type: "organizations" as const, id, attributes: { name } } };
      return flatten(await data(organizationsApi.POST("/organizations", { body })));
    },
    onSuccess: useSaved(),
  });
}

export function useRenameOrganization(id: string) {
  return useMutation({
    mutationFn: async (name: string) => {
      const body = { data: { type: "organizations" as const, id, attributes: { name } } };
      return flatten(
        await data(organizationsApi.PATCH("/organizations/{id}", { params: { path: { id } }, body })),
      );
    },
    onSuccess: useSaved(),
  });
}

/** Which organization it is for travels as a relationship, not as an attribute. */
export function useAddMember(organization: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (attributes: MemberInput) =>
      flatten(
        await data(
          membershipsApi.POST("/memberships", {
            body: {
              data: {
                type: "memberships",
                id: newId("mbr"),
                attributes,
                relationships: { organization: { data: { type: "organizations", id: organization } } },
              },
            },
          }),
        ),
      ),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: keys.members(organization) }),
  });
}

/** Whoever changes their own role sees the organization differently, so it is asked for again. */
export function useChangeRole({ id, organizationId }: Membership) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (role: Membership["role"]) => {
      const path = { params: { path: { id } } };
      return role === "manager"
        ? data(membershipsApi.POST("/memberships/{id}/promote", path))
        : data(membershipsApi.POST("/memberships/{id}/demote", path));
    },
    onSuccess: () =>
      Promise.all([
        queryClient.invalidateQueries({ queryKey: keys.members(organizationId) }),
        queryClient.invalidateQueries({ queryKey: keys.one(organizationId) }),
        queryClient.invalidateQueries({ queryKey: keys.list }),
      ]),
  });
}

/**
 * Only the list of organizations is asked again here: after leaving, the
 * organization answers 404, and its page is still on screen. The caller asks
 * for the members again when it stays.
 */
export function useRemoveMember({ id, organizationId }: Membership) {
  const queryClient = useQueryClient();
  const mutation = useMutation({
    mutationFn: () => membershipsApi.DELETE("/memberships/{id}", { params: { path: { id } } }),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: keys.list }),
  });
  return {
    ...mutation,
    reload: () => queryClient.invalidateQueries({ queryKey: keys.members(organizationId) }),
    forget: () => {
      queryClient.removeQueries({ queryKey: keys.one(organizationId) });
      queryClient.removeQueries({ queryKey: keys.members(organizationId) });
      queryClient.removeQueries({ queryKey: ["activities"] });
    },
  };
}
