import { queryOptions } from "@tanstack/react-query";
import { data, identityApi } from "@/api";

/** Who is signed in, for the user menu (identity context, GET /api/me). */
export const meQuery = queryOptions({
  queryKey: ["identity", "me"],
  queryFn: ({ signal }) => data(identityApi.GET("/me", { signal })),
  staleTime: 5 * 60_000,
});
