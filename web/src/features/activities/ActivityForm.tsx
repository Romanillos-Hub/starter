import { zodResolver } from "@hookform/resolvers/zod";
import { useInfiniteQuery } from "@tanstack/react-query";
import { type ReactNode, useEffect, useId } from "react";
import { useForm } from "react-hook-form";
import { useTranslation } from "react-i18next";
import { z } from "zod";
import { isApiError } from "@/api";
import { membershipsQuery } from "@/api/organizations";
import { errorMessage, problemMessage } from "@/i18n";
import { fromLocalInput, toLocalInput } from "@/lib/format";
import { Alert, AlertDescription } from "@/ui/alert";
import { Button } from "@/ui/button";
import { Field, FieldDescription, FieldError, FieldGroup, FieldLabel } from "@/ui/field";
import { Input } from "@/ui/input";
import { NativeSelect } from "@/ui/native-select";
import { type ActivityInput, PLACES, TITLE } from "./queries";

// Messages are slugs: the same sentences the server's refusal would show.
const schema = z
  .object({
    title: z.string().trim().min(1, "activity-title-required").max(TITLE.max, "activity-title-too-long"),
    startsAt: z.string().min(1, "activity-date-invalid"),
    endsAt: z.string(),
    places: z
      .number("activity-places-invalid")
      .int("activity-places-invalid")
      .min(PLACES.min, "activity-places-invalid")
      .max(PLACES.max, "activity-places-invalid"),
    leader: z.string(),
  })
  .refine(({ startsAt, endsAt }) => !endsAt || endsAt > startsAt, {
    path: ["endsAt"],
    message: "activity-ends-before-start",
  });
type Values = z.infer<typeof schema>;
const LIMITS = { title: TITLE, startsAt: {}, endsAt: {}, places: PLACES, leader: {} };
const isField = (name: string | undefined): name is keyof Values => name !== undefined && name in LIMITS;

/**
 * Planning and editing. `leader` is a relationship, not an attribute, and to
 * the form it is one more field: the API's refusal of it lands there too.
 */
export function ActivityForm({
  organization,
  initial,
  submitLabel,
  onSubmit,
  cancel,
}: {
  organization: string;
  initial?: ActivityInput;
  submitLabel: string;
  /**
   * Resolves when the page after saving is on screen. `changed` is only what
   * the person touched: an edit sends that, so what this form could not show
   * (a leader whose name has not arrived) is never overwritten.
   */
  onSubmit: (activity: ActivityInput, changed: Partial<ActivityInput>) => Promise<void>;
  cancel: ReactNode;
}) {
  const { t } = useTranslation();
  const id = useId();
  // Everyone can lead, so every page is needed.
  const members = useInfiniteQuery(membershipsQuery(organization));
  const { hasNextPage, isFetching, isError, fetchNextPage } = members;
  useEffect(() => {
    if (hasNextPage && !isFetching && !isError) void fetchNextPage();
  }, [hasNextPage, isFetching, isError, fetchNextPage]);
  const form = useForm<Values>({
    resolver: zodResolver(schema),
    defaultValues: {
      title: initial?.title ?? "",
      startsAt: initial ? toLocalInput(initial.startsAt) : "",
      endsAt: initial?.endsAt ? toLocalInput(initial.endsAt) : "",
      places: initial?.places ?? 10,
      leader: initial?.leader ?? "",
    },
  });
  const { errors, isSubmitting, dirtyFields } = form.formState;

  const submit = form.handleSubmit(async ({ title, startsAt, endsAt, places, leader }) => {
    try {
      const activity: ActivityInput = {
        title,
        startsAt: fromLocalInput(startsAt),
        endsAt: endsAt ? fromLocalInput(endsAt) : null,
        places,
        leader: leader || null,
      };
      const changed = Object.entries(activity).filter(([field]) => dirtyFields[field as keyof Values]);
      await onSubmit(activity, Object.fromEntries(changed));
    } catch (error) {
      const problems = isApiError(error) ? error.problems : [];
      for (const problem of problems) {
        if (isField(problem.attribute)) {
          const message = problemMessage(problem, LIMITS[problem.attribute]);
          form.setError(problem.attribute, { type: "server", message });
        }
      }
      if (!problems.some((problem) => isField(problem.attribute)))
        form.setError("root", { message: errorMessage(error) });
    }
  });

  // A client-side message is a slug; a server one is already a sentence.
  const message = (field: keyof Values) => {
    const error = errors[field];
    if (!error?.message || error.type === "server") return error?.message;
    return problemMessage({ slug: error.message, params: LIMITS[field] });
  };
  const control = (field: keyof Values, help = false) => ({
    id: `${id}-${field}`,
    "aria-invalid": !!errors[field],
    "aria-describedby":
      [help && `${id}-${field}-help`, errors[field] && `${id}-${field}-error`].filter(Boolean).join(" ") ||
      undefined,
  });
  const error = (field: keyof Values) => (
    <FieldError id={`${id}-${field}-error`}>{message(field)}</FieldError>
  );

  return (
    <form onSubmit={submit} noValidate className="flex flex-col gap-6">
      {errors.root && (
        <Alert tone="danger">
          <AlertDescription>{errors.root.message}</AlertDescription>
        </Alert>
      )}
      <fieldset disabled={isSubmitting} className="contents">
        <FieldGroup>
          <Field invalid={!!errors.title}>
            <FieldLabel htmlFor={`${id}-title`}>{t("activities.form.title")}</FieldLabel>
            <Input autoComplete="off" {...control("title", true)} {...form.register("title")} />
            <FieldDescription id={`${id}-title-help`}>
              {t("activities.form.titleHelp", TITLE)}
            </FieldDescription>
            {error("title")}
          </Field>
          <div className="grid gap-4 sm:grid-cols-2">
            <Field invalid={!!errors.startsAt}>
              <FieldLabel htmlFor={`${id}-startsAt`}>{t("activities.form.startsAt")}</FieldLabel>
              <Input type="datetime-local" {...control("startsAt")} {...form.register("startsAt")} />
              {error("startsAt")}
            </Field>
            <Field invalid={!!errors.endsAt}>
              <FieldLabel htmlFor={`${id}-endsAt`}>{t("activities.form.endsAt")}</FieldLabel>
              <Input type="datetime-local" {...control("endsAt", true)} {...form.register("endsAt")} />
              <FieldDescription id={`${id}-endsAt-help`}>{t("activities.form.endsAtHelp")}</FieldDescription>
              {error("endsAt")}
            </Field>
          </div>
          <div className="grid gap-4 sm:grid-cols-2">
            <Field invalid={!!errors.places}>
              <FieldLabel htmlFor={`${id}-places`}>{t("activities.form.places")}</FieldLabel>
              <Input
                type="number"
                min={PLACES.min}
                max={PLACES.max}
                {...control("places")}
                {...form.register("places", { valueAsNumber: true })}
              />
              {error("places")}
            </Field>
            <Field invalid={!!errors.leader}>
              <FieldLabel htmlFor={`${id}-leader`}>{t("activities.form.leader")}</FieldLabel>
              {/* The options arrive after the form: without the key the browser would show the first one. */}
              <NativeSelect
                key={members.data?.length ?? 0}
                {...control("leader", true)}
                {...form.register("leader")}
              >
                <option value="">{t("activities.nobody")}</option>
                {members.data?.map(({ id: membership, email }) => (
                  <option key={membership} value={membership}>
                    {email}
                  </option>
                ))}
              </NativeSelect>
              <FieldDescription id={`${id}-leader-help`}>{t("activities.form.leaderHelp")}</FieldDescription>
              {error("leader")}
            </Field>
          </div>
        </FieldGroup>
      </fieldset>
      <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
        {cancel}
        <Button type="submit" pending={isSubmitting}>
          {isSubmitting ? t("common.saving") : submitLabel}
        </Button>
      </div>
    </form>
  );
}
