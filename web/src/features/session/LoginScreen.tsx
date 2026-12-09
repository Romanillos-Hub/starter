import { zodResolver } from "@hookform/resolvers/zod";
import { useId, useState } from "react";
import { useForm } from "react-hook-form";
import { useTranslation } from "react-i18next";
import { z } from "zod";
import { session } from "@/api";
import { errorMessage } from "@/i18n";
import { Alert, AlertDescription } from "@/ui/alert";
import { BrandSymbol } from "@/ui/brand-mark.gen";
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

/**
 * `home`: where the brand above the form leads. The public site when the
 * project has one (the way out of the app), otherwise the app's front door.
 */
export function LoginScreen({
  expired,
  onLoggedIn,
  home,
}: {
  expired: boolean;
  /** Resolves when the page after the login is on screen. */
  onLoggedIn: () => Promise<void>;
  home: { href: string; isSite: boolean };
}) {
  const { t } = useTranslation();
  const id = useId();
  const form = useForm<Values>({ resolver: zodResolver(schema), defaultValues: { email: "", password: "" } });
  const { errors, isSubmitting } = form.formState;
  // Signed in: the form stays locked until this screen goes away. The router
  // may still be loading the next page when the request answers.
  const [signedIn, setSignedIn] = useState(false);
  const pending = isSubmitting || signedIn;

  const submit = form.handleSubmit(async ({ email, password }) => {
    try {
      await session.login(email, password);
    } catch (error) {
      form.setError("root", { message: errorMessage(error) });
      return;
    }
    setSignedIn(true);
    await onLoggedIn();
  });

  return (
    <main className="grid min-h-dvh place-items-center p-4">
      <div className="flex w-full max-w-sm flex-col items-start gap-6">
        <a
          href={home.href}
          aria-label={home.isSite ? t("session.toSite", { name: t("app.name") }) : undefined}
          className="flex min-h-hit items-center gap-2 rounded-md font-display text-lg font-bold tracking-display text-text focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus"
        >
          <BrandSymbol className="size-8 text-primary [--rh-star:var(--color-accent)]" />
          {t("app.name")}
        </a>
        <Card className="w-full">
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
              {/* disabled fieldset: nothing in the form can change or submit while signing in. */}
              <fieldset disabled={pending} className="contents">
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
                  <Button type="submit" pending={pending}>
                    {pending ? t("session.submitting") : t("session.submit")}
                  </Button>
                </FieldGroup>
              </fieldset>
            </form>
          </CardContent>
        </Card>
      </div>
    </main>
  );
}
