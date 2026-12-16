import { useInfiniteQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { useSession } from "@/api";
import { errorMessage } from "@/i18n";
import { useListTexts } from "@/i18n/list-texts";
import { Alert, AlertDescription } from "@/ui/alert";
import { Button } from "@/ui/button";
import { PagedList } from "@/ui/paged-list";
import { type Activity, signUpsForQuery, useCancelSignUp, useSignUp } from "./queries";

/** My place in the activity and, for a manager, everyone's. */
export function SignUpPanel({ activity, manages }: { activity: Activity; manages: boolean }) {
  const { t } = useTranslation();
  const texts = useListTexts("signUps");
  const session = useSession();
  const signUps = useInfiniteQuery(signUpsForQuery(activity.id));
  const signUp = useSignUp(activity.id);
  const giveUp = useCancelSignUp();
  const me = session.status === "authenticated" ? session.user.id : undefined;

  const confirmed = signUps.data?.filter((one) => one.state === "confirmed");
  const mine = confirmed?.find((one) => one.participant?.userId === me);
  const open = activity.state === "published" && new Date(activity.startsAt) > new Date();
  const full = activity.placesTaken >= activity.places;
  const failure = signUp.error ?? giveUp.error;

  return (
    <section aria-label={t("signUps.panel")} className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center justify-between gap-4 rounded-lg border bg-surface p-4">
        <div>
          <p className="font-medium">
            {t("activities.placesTaken", { taken: activity.placesTaken, places: activity.places })}
          </p>
          <p role="status" className="text-sm text-text-muted">
            {mine ? t("signUps.in") : open ? t(full ? "signUps.full" : "signUps.out") : t("signUps.closed")}
          </p>
        </div>
        {/* Until my own place is known there is nothing to offer. */}
        {confirmed &&
          (mine ? (
            <Button
              variant="outline"
              pending={giveUp.isPending}
              onClick={() => {
                signUp.reset();
                giveUp.mutate(mine.id);
              }}
            >
              {t("signUps.cancel")}
            </Button>
          ) : (
            open && (
              <Button
                disabled={full}
                pending={signUp.isPending}
                onClick={() => {
                  giveUp.reset();
                  signUp.mutate();
                }}
              >
                {t("signUps.action")}
              </Button>
            )
          ))}
      </div>
      {failure && (
        <Alert tone="danger">
          <AlertDescription>{errorMessage(failure)}</AlertDescription>
        </Alert>
      )}
      {manages && (
        <>
          <h2 className="font-display text-xl leading-tight font-bold">{t("signUps.people")}</h2>
          <PagedList
            label={t("signUps.people")}
            query={{ ...signUps, data: confirmed }}
            error={errorMessage(signUps.error)}
            texts={texts}
            empty={<p className="text-sm text-text-muted">{t("signUps.nobody")}</p>}
          >
            {(one) => (
              <li key={one.id} className="rounded-lg border bg-surface px-4 py-2 text-sm break-all">
                {one.participant?.email ?? t("signUps.gone")}
              </li>
            )}
          </PagedList>
        </>
      )}
    </section>
  );
}
