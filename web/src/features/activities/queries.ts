import { infiniteQueryOptions, queryOptions, useMutation, useQueryClient } from "@tanstack/react-query";
import { activitiesApi, data, type Flat, flatten, flattenPage, included, signUpsApi } from "@/api";
import type { components as Activities } from "@/api/activity";
import type { components as SignUps } from "@/api/sign_up";
import { newId } from "@/lib/prefixed-id";

type Schemas = Activities["schemas"];
export type Activity = Flat<Schemas["ActivityResource"]>;
export type ActivityState = Schemas["ActivityState"];
export type SignUp = Flat<SignUps["schemas"]["SignUpResource"]>;

/** What the form holds: the attributes, and who leads it (a membership) or nobody. */
export type ActivityInput = Required<Schemas["PlanActivityDocument"]["data"]["attributes"]> & {
  leader: string | null;
};

/** The limits the API enforces (api/openapi/activity.yaml). */
export const TITLE = { max: 120 } as const;
export const PLACES = { min: 1, max: 10_000 } as const;
export const REASON = { max: 500 } as const;

export const SORTS = ["startsAt", "-startsAt", "title", "-title"] as const;
export const STATES = ["draft", "published", "cancelled"] as const satisfies readonly ActivityState[];
/** How a person looks at the list: it lives in the page's address. */
export interface ActivitySearch {
  sort?: (typeof SORTS)[number] | undefined;
  state?: ActivityState | undefined;
}

const keys = {
  all: ["activities"] as const,
  lists: (organization: string) => ["activities", "list", organization] as const,
  one: (id: string) => ["activities", "one", id] as const,
  signUps: ["activities", "sign-ups"] as const,
};

export const activitiesQuery = (organization: string, { sort, state }: ActivitySearch) =>
  infiniteQueryOptions({
    queryKey: [...keys.lists(organization), sort, state] as const,
    queryFn: async ({ pageParam, signal }) =>
      flattenPage(
        await data(
          activitiesApi.GET("/activities", {
            params: {
              query: {
                "filter[organization]": organization,
                "filter[state]": state,
                sort,
                "page[after]": pageParam,
              },
            },
            signal,
          }),
        ),
      ),
    initialPageParam: undefined as string | undefined,
    getNextPageParam: (page) => page.next,
    select: ({ pages }) => pages.flatMap((page) => page.items),
  });

/** One activity and, in the same answer, whoever leads it. */
export const activityQuery = (id: string) =>
  queryOptions({
    queryKey: keys.one(id),
    queryFn: async ({ signal }) => {
      const params = { path: { id }, query: { include: ["leader" as const] } };
      const document = await data(activitiesApi.GET("/activities/{id}", { params, signal }));
      const activity = flatten(document);
      const leader = included(document, "memberships").get(activity.leaderId ?? "");
      return { ...activity, leader };
    },
  });

/**
 * The sign-ups for one activity with who they are: every one for a manager,
 * only their own for anyone else (the API decides).
 */
export const signUpsForQuery = (activity: string) =>
  infiniteQueryOptions({
    queryKey: [...keys.signUps, "for", activity] as const,
    queryFn: async ({ pageParam, signal }) => {
      const query = {
        "filter[activity]": activity,
        include: ["participant" as const],
        "page[size]": 200,
        "page[after]": pageParam,
      };
      const document = await data(signUpsApi.GET("/sign-ups", { params: { query }, signal }));
      const people = included(document, "memberships");
      const { items, next } = flattenPage(document);
      return { items: items.map((one) => ({ ...one, participant: people.get(one.participantId) })), next };
    },
    initialPageParam: undefined as string | undefined,
    getNextPageParam: (page) => page.next,
    select: ({ pages }) => pages.flatMap((page) => page.items),
  });

/** What I signed up for, each with its activity: one request, not one per row. */
export const mySignUpsQuery = infiniteQueryOptions({
  queryKey: [...keys.signUps, "mine"] as const,
  queryFn: async ({ pageParam, signal }) => {
    const query = { include: ["activity" as const], "page[after]": pageParam };
    const document = await data(signUpsApi.GET("/sign-ups", { params: { query }, signal }));
    const activities = included(document, "activities");
    const { items, next } = flattenPage(document);
    return { items: items.map((one) => ({ ...one, activity: activities.get(one.activityId) })), next };
  },
  initialPageParam: undefined as string | undefined,
  getNextPageParam: (page) => page.next,
  select: ({ pages }) => pages.flatMap((page) => page.items),
});

/** An activity is in lists, in its page and in sign-ups: after a change, what is on screen is asked again. */
function useReload() {
  const queryClient = useQueryClient();
  return () => queryClient.invalidateQueries({ queryKey: keys.all });
}

const leaderOf = (leader: string | null) => ({
  leader: { data: leader ? { type: "memberships" as const, id: leader } : null },
});

export function usePlanActivity(organization: string) {
  return useMutation({
    mutationFn: async ({ leader, ...attributes }: ActivityInput) =>
      flatten(
        await data(
          activitiesApi.POST("/activities", {
            body: {
              data: {
                type: "activities",
                id: newId("act"),
                attributes,
                relationships: {
                  organization: { data: { type: "organizations", id: organization } },
                  ...leaderOf(leader),
                },
              },
            },
          }),
        ),
      ),
    onSuccess: useReload(),
  });
}

/** Only what changed is sent; `null` empties the end and the leader. */
export function useEditActivity(id: string) {
  return useMutation({
    mutationFn: async ({ leader, ...attributes }: Partial<ActivityInput>) =>
      flatten(
        await data(
          activitiesApi.PATCH("/activities/{id}", {
            params: { path: { id } },
            body: {
              data: {
                type: "activities",
                id,
                attributes,
                ...(leader !== undefined && { relationships: leaderOf(leader) }),
              },
            },
          }),
        ),
      ),
    onSuccess: useReload(),
  });
}

export function usePublishActivity(id: string) {
  return useMutation({
    mutationFn: () => data(activitiesApi.POST("/activities/{id}/publish", { params: { path: { id } } })),
    onSuccess: useReload(),
  });
}

/** The reason is an argument of the action, so it goes in the document's `meta`. */
export function useCancelActivity(id: string) {
  return useMutation({
    mutationFn: (reason: string) =>
      data(
        activitiesApi.POST("/activities/{id}/cancel", {
          params: { path: { id } },
          body: { meta: { reason } },
        }),
      ),
    onSuccess: useReload(),
  });
}

/** A sign-up says which activity, and nothing else. Who signs up is whoever asks. */
export function useSignUp(activity: string) {
  return useMutation({
    mutationFn: () =>
      data(
        signUpsApi.POST("/sign-ups", {
          body: {
            data: {
              type: "sign-ups",
              id: newId("sgn"),
              relationships: { activity: { data: { type: "activities", id: activity } } },
            },
          },
        }),
      ),
    // Also when it is refused: somebody took the last place, and the page should say so.
    onSettled: useReload(),
  });
}

export function useCancelSignUp() {
  return useMutation({
    mutationFn: (id: string) => data(signUpsApi.POST("/sign-ups/{id}/cancel", { params: { path: { id } } })),
    onSuccess: useReload(),
  });
}
