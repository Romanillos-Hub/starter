/**
 * An organization and who is in it: what more than one feature reads. The
 * organizations feature changes them; activities ask who manages and who can
 * lead.
 */
import { infiniteQueryOptions, queryOptions } from "@tanstack/react-query";
import { data, type Flat, flatten, flattenPage, membershipsApi, organizationsApi } from ".";
import type { components as Memberships } from "./membership";
import type { components as Organizations } from "./organization";

export type Organization = Flat<Organizations["schemas"]["OrganizationResource"]>;
export type Membership = Flat<Memberships["schemas"]["MembershipResource"]>;

export const organizationKeys = {
  list: ["organizations", "list"] as const,
  one: (id: string) => ["organizations", "one", id] as const,
  members: (id: string) => ["organizations", "members", id] as const,
};

export const organizationQuery = (id: string) =>
  queryOptions({
    queryKey: organizationKeys.one(id),
    queryFn: async ({ signal }) =>
      flatten(await data(organizationsApi.GET("/organizations/{id}", { params: { path: { id } }, signal }))),
  });

/** Everyone in an organization, a page at a time. */
export const membershipsQuery = (organization: string) =>
  infiniteQueryOptions({
    queryKey: organizationKeys.members(organization),
    queryFn: async ({ pageParam, signal }) =>
      flattenPage(
        await data(
          membershipsApi.GET("/memberships", {
            params: { query: { "filter[organization]": organization, "page[after]": pageParam } },
            signal,
          }),
        ),
      ),
    initialPageParam: undefined as string | undefined,
    getNextPageParam: (page) => page.next,
    select: ({ pages }) => pages.flatMap((page) => page.items),
  });
