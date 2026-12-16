import { zodResolver } from "@hookform/resolvers/zod";
import { useId, useState } from "react";
import { useForm } from "react-hook-form";
import { useTranslation } from "react-i18next";
import { z } from "zod";
import { isApiError } from "@/api";
import { errorMessage, problemMessage } from "@/i18n";
import { Alert, AlertDescription } from "@/ui/alert";
import { Button } from "@/ui/button";
import { Field, FieldDescription, FieldError, FieldLabel } from "@/ui/field";
import { Input } from "@/ui/input";
import { NativeSelect } from "@/ui/native-select";
import { useAddMember } from "./queries";

/** Adding someone who already has an account. Stays on the page, ready for the next one. */
export function AddMemberForm({ organization }: { organization: string }) {
  const { t } = useTranslation();
  const id = useId();
  const add = useAddMember(organization);
  const [added, setAdded] = useState<string>();
  const schema = z.object({
    email: z.email(t("validation.email")),
    role: z.enum(["member", "manager"]),
  });
  const form = useForm<z.infer<typeof schema>>({
    resolver: zodResolver(schema),
    defaultValues: { email: "", role: "member" },
  });
  const { errors, isSubmitting } = form.formState;

  const submit = form.handleSubmit(async (member) => {
    setAdded(undefined);
    try {
      setAdded((await add.mutateAsync(member)).email);
      form.reset();
    } catch (error) {
      const problem = isApiError(error) ? error.problems.find((p) => p.attribute === "email") : undefined;
      if (problem) form.setError("email", { message: problemMessage(problem) });
      else form.setError("root", { message: errorMessage(error) });
    }
  });

  return (
    <form
      onSubmit={submit}
      noValidate
      aria-labelledby={`${id}-title`}
      className="flex flex-col gap-4 rounded-lg border bg-surface p-4"
    >
      <h2 id={`${id}-title`} className="font-medium">
        {t("members.add.title")}
      </h2>
      {errors.root && (
        <Alert tone="danger">
          <AlertDescription>{errors.root.message}</AlertDescription>
        </Alert>
      )}
      <fieldset disabled={isSubmitting} className="grid gap-4 sm:grid-cols-[1fr_12rem]">
        <Field invalid={!!errors.email}>
          <FieldLabel htmlFor={`${id}-email`}>{t("session.email")}</FieldLabel>
          <Input
            id={`${id}-email`}
            type="email"
            autoComplete="off"
            aria-invalid={!!errors.email}
            aria-describedby={`${id}-email-help${errors.email ? ` ${id}-email-error` : ""}`}
            {...form.register("email")}
          />
          <FieldDescription id={`${id}-email-help`}>{t("members.add.emailHelp")}</FieldDescription>
          <FieldError id={`${id}-email-error`}>{errors.email?.message}</FieldError>
        </Field>
        <Field>
          <FieldLabel htmlFor={`${id}-role`}>{t("members.add.role")}</FieldLabel>
          <NativeSelect id={`${id}-role`} {...form.register("role")}>
            <option value="member">{t("members.roles.member")}</option>
            <option value="manager">{t("members.roles.manager")}</option>
          </NativeSelect>
        </Field>
      </fieldset>
      <div className="flex flex-wrap items-center justify-between gap-3">
        <p role="status" className="text-sm break-words">
          {added && t("members.add.done", { email: added })}
        </p>
        <Button type="submit" pending={isSubmitting}>
          {isSubmitting ? t("common.saving") : t("members.add.action")}
        </Button>
      </div>
    </form>
  );
}
