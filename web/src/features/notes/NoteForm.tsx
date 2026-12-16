import { zodResolver } from "@hookform/resolvers/zod";
import type { ReactNode } from "react";
import { useId } from "react";
import { useForm } from "react-hook-form";
import { useTranslation } from "react-i18next";
import { z } from "zod";
import { isApiError } from "@/api";
import { errorMessage, problemMessage } from "@/i18n";
import { Alert, AlertDescription } from "@/ui/alert";
import { Button } from "@/ui/button";
import { Field, FieldDescription, FieldError, FieldGroup, FieldLabel } from "@/ui/field";
import { Input } from "@/ui/input";
import { Textarea } from "@/ui/textarea";
import { BODY, type NoteInput, TITLE } from "./queries";

// Messages are slugs: the same sentences the server's refusal would show.
const schema = z.object({
  title: z.string().trim().min(1, "note-title-required").max(TITLE.max, "note-title-too-long"),
  body: z.string().max(BODY.max, "note-body-too-long"),
});
type Values = z.infer<typeof schema>;
const SLUGS = ["note-title-required", "note-title-too-long", "note-body-too-long"] as const;
type Slug = (typeof SLUGS)[number];
const LIMITS = { title: TITLE, body: BODY };
const isField = (name: string | undefined): name is keyof Values => name !== undefined && name in LIMITS;

/**
 * Writing and editing are the same form; what differs is what happens on
 * submit. `onSubmit` throws the API's error and the form puts it where it
 * belongs: under its field, or above the form.
 */
export function NoteForm({
  initial = { title: "", body: "" },
  submitLabel,
  onSubmit,
  cancel,
}: {
  initial?: NoteInput;
  submitLabel: string;
  /** Resolves when the page after saving is on screen: the form stays busy until then. */
  onSubmit: (note: NoteInput) => Promise<void>;
  cancel: ReactNode;
}) {
  const { t } = useTranslation();
  const id = useId();
  const form = useForm<Values>({ resolver: zodResolver(schema), defaultValues: initial });
  const { errors, isSubmitting } = form.formState;

  const submit = form.handleSubmit(async (values) => {
    try {
      await onSubmit(values);
    } catch (error) {
      // The API says which attribute each problem is about; a failure about
      // none of these fields is about the whole form.
      const problems = isApiError(error) ? error.problems : [];
      for (const problem of problems) {
        if (isField(problem.attribute))
          form.setError(problem.attribute, { message: problemMessage(problem, LIMITS[problem.attribute]) });
      }
      if (!problems.some((problem) => isField(problem.attribute)))
        form.setError("root", { message: errorMessage(error) });
    }
  });

  // A client-side message is a slug; a server one is already a sentence.
  const message = (field: keyof Values) => {
    const text = errors[field]?.message;
    if (!text) return undefined;
    return (SLUGS as readonly string[]).includes(text) ? t(`errors.${text as Slug}`, LIMITS[field]) : text;
  };

  return (
    <form onSubmit={submit} noValidate className="flex flex-col gap-6">
      {errors.root && (
        <Alert tone="danger">
          <AlertDescription>{errors.root.message}</AlertDescription>
        </Alert>
      )}
      {/* While saving, and until the saved note is on screen, nothing can change or submit. */}
      <fieldset disabled={isSubmitting} className="contents">
        <FieldGroup>
          <Field invalid={!!errors.title}>
            <FieldLabel htmlFor={`${id}-title`}>{t("notes.form.title")}</FieldLabel>
            <Input
              id={`${id}-title`}
              autoComplete="off"
              aria-invalid={!!errors.title}
              aria-describedby={`${id}-title-help${errors.title ? ` ${id}-title-error` : ""}`}
              {...form.register("title")}
            />
            <FieldDescription id={`${id}-title-help`}>{t("notes.form.titleHelp", TITLE)}</FieldDescription>
            <FieldError id={`${id}-title-error`}>{message("title")}</FieldError>
          </Field>
          <Field invalid={!!errors.body}>
            <FieldLabel htmlFor={`${id}-body`}>{t("notes.form.body")}</FieldLabel>
            <Textarea
              id={`${id}-body`}
              aria-invalid={!!errors.body}
              aria-describedby={`${id}-body-help${errors.body ? ` ${id}-body-error` : ""}`}
              {...form.register("body")}
            />
            <FieldDescription id={`${id}-body-help`}>{t("notes.form.bodyHelp", BODY)}</FieldDescription>
            <FieldError id={`${id}-body-error`}>{message("body")}</FieldError>
          </Field>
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
