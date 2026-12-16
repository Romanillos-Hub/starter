import { useTranslation } from "react-i18next";

/** The sentences of a `PagedList`: the shared ones and the three each list has of its own. */
export function useListTexts(list: "organizations" | "members" | "activities" | "signUps") {
  const { t } = useTranslation();
  return {
    loading: t(`${list}.loading`),
    loadError: t(`${list}.loadError`),
    moreError: t(`${list}.moreError`),
    retry: t("common.retry"),
    loadMore: t("common.loadMore"),
    loadingMore: t("common.loadingMore"),
  };
}
