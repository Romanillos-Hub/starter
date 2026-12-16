import { zodResolver } from "@hookform/resolvers/zod";
import { type ReactNode, useId } from "react";
import { useForm } from "react-hook-form";
import { useTranslation } from "react-i18next";
import { z } from "zod";
import { isApiError } from "@/api";
import { errorMessage, problemMessage } from "@/i18n";
import { Alert, AlertDescription } from "@/ui/alert";
import { Button } from "@/ui/button";
import { Field, FieldDescription, FieldError, FieldLabel } from "@/ui/field";
import { Input } from "@/ui/input";
import { NAME } from "./queries";

const schema = z.object({
  name: z.string().trim().min(1, "organization-name-required").max(NAME.max, "organization-name-too-long"),
});

/** Registering and renaming: the same one field. See `NoteForm`. */
export function NameForm({
  initial = "",
  submitLabel,
  onSubmit,
  cancel,
}: {
  initial?: string;
  submitLabel: string;
  /** Resolves when the page after saving is on screen. */
  onSubmit: (name: string) => Promise<void>;
  cancel: ReactNode;
}) {
  const { t } = useTranslation();
  const id = useId();
  const form = useForm({ resolver: zodResolver(schema), defaultValues: { name: initial } });
  const { errors, isSubmitting } = form.formState;

  const submit = form.handleSubmit(async ({ name }) => {
    try {
      await onSubmit(name);
    } catch (error) {
      const problem = isApiError(error) ? error.problems.find((p) => p.attribute === "name") : undefined;
      if (problem) form.setError("name", { type: "server", message: problemMessage(problem, NAME) });
      else form.setError("root", { message: errorMessage(error) });
    }
  });
  const error = errors.name;
  const message =
    error?.type === "server"
      ? error.message
      : error && problemMessage({ slug: error.message ?? "", params: NAME });

  return (
    <form onSubmit={submit} noValidate className="flex flex-col gap-6">
      {errors.root && (
        <Alert tone="danger">
          <AlertDescription>{errors.root.message}</AlertDescription>
        </Alert>
      )}
      <fieldset disabled={isSubmitting} className="contents">
        <Field invalid={!!error}>
          <FieldLabel htmlFor={`${id}-name`}>{t("organizations.form.name")}</FieldLabel>
          <Input
            id={`${id}-name`}
            autoComplete="organization"
            aria-invalid={!!error}
            aria-describedby={`${id}-name-help${error ? ` ${id}-name-error` : ""}`}
            {...form.register("name")}
          />
          <FieldDescription id={`${id}-name-help`}>{t("organizations.form.nameHelp", NAME)}</FieldDescription>
          <FieldError id={`${id}-name-error`}>{message}</FieldError>
        </Field>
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
