import { zodResolver } from "@hookform/resolvers/zod";
import { useId } from "react";
import { useForm } from "react-hook-form";
import { useTranslation } from "react-i18next";
import { z } from "zod";
import { session } from "@/api";
import { errorMessage } from "@/i18n";
import { Alert, AlertDescription } from "@/ui/alert";
import { Button } from "@/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/ui/card";
import { Field, FieldError, FieldGroup, FieldLabel } from "@/ui/field";
import { Input } from "@/ui/input";

// Messages are translation keys: the schema is built once, the language can change.
const schema = z.object({
  email: z.email("validation.email"),
  password: z.string().min(1, "validation.required"),
});
type Values = z.infer<typeof schema>;
type MessageKey = "validation.email" | "validation.required";

export function LoginScreen({ expired, onLoggedIn }: { expired: boolean; onLoggedIn: () => void }) {
  const { t } = useTranslation();
  const id = useId();
  const form = useForm<Values>({ resolver: zodResolver(schema), defaultValues: { email: "", password: "" } });
  const { errors, isSubmitting } = form.formState;

  const submit = form.handleSubmit(async ({ email, password }) => {
    try {
      await session.login(email, password);
      onLoggedIn();
    } catch (error) {
      form.setError("root", { message: errorMessage(error) });
    }
  });

  return (
    <main className="grid min-h-dvh place-items-center p-4">
      <Card className="w-full max-w-sm">
        <CardHeader>
          <CardTitle as="h1">{t("session.title")}</CardTitle>
        </CardHeader>
        <CardContent>
          {expired && !errors.root && (
            <Alert tone="info" role="status">
              <AlertDescription>{t("session.expired")}</AlertDescription>
            </Alert>
          )}
          {errors.root && (
            <Alert tone="danger">
              <AlertDescription>{errors.root.message}</AlertDescription>
            </Alert>
          )}
          <form onSubmit={submit} noValidate>
            <FieldGroup>
              <Field invalid={!!errors.email}>
                <FieldLabel htmlFor={`${id}-email`}>{t("session.email")}</FieldLabel>
                <Input
                  id={`${id}-email`}
                  type="email"
                  autoComplete="username"
                  aria-invalid={!!errors.email}
                  aria-describedby={errors.email ? `${id}-email-error` : undefined}
                  {...form.register("email")}
                />
                <FieldError id={`${id}-email-error`}>
                  {errors.email?.message && t(errors.email.message as MessageKey)}
                </FieldError>
              </Field>
              <Field invalid={!!errors.password}>
                <FieldLabel htmlFor={`${id}-password`}>{t("session.password")}</FieldLabel>
                <Input
                  id={`${id}-password`}
                  type="password"
                  autoComplete="current-password"
                  aria-invalid={!!errors.password}
                  aria-describedby={errors.password ? `${id}-password-error` : undefined}
                  {...form.register("password")}
                />
                <FieldError id={`${id}-password-error`}>
                  {errors.password?.message && t(errors.password.message as MessageKey)}
                </FieldError>
              </Field>
              <Button type="submit" disabled={isSubmitting}>
                {t("session.submit")}
              </Button>
            </FieldGroup>
          </form>
        </CardContent>
      </Card>
    </main>
  );
}
