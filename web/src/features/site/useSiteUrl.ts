import { useQuery } from "@tanstack/react-query";
import { data, flatten, isApiError, siteApi } from "@/api";

/**
 * The project's public site (`GET /api/site`), for the app's ways back to
 * it: the login's brand, the tour's card. `null` when the project has none
 * (the API answers 404) or while it is still being asked; nothing waits on it.
 */
export function useSiteUrl(): string | null {
  const { data: site } = useQuery({
    queryKey: ["site"],
    queryFn: async () => {
      try {
        return flatten(await data(siteApi.GET("/site")));
      } catch (error) {
        if (isApiError(error) && error.status === 404) return null;
        throw error;
      }
    },
    staleTime: Number.POSITIVE_INFINITY,
    retry: false,
  });
  return site?.url ?? null;
}
