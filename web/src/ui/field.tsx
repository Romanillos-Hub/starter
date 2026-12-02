import type * as React from "react";
import { cn } from "./cn";

/** One labelled control with its help text and its error. */
function Field({ className, invalid, ...props }: React.ComponentProps<"div"> & { invalid?: boolean }) {
  return (
    <div
      data-slot="field"
      data-invalid={invalid || undefined}
      className={cn("group/field flex w-full flex-col gap-2", className)}
      {...props}
    />
  );
}

/** Pass `htmlFor`: the id of the control this labels. */
function FieldLabel({ className, htmlFor, ...props }: React.ComponentProps<"label"> & { htmlFor: string }) {
  return (
    // biome-ignore lint/a11y/noLabelWithoutControl: `htmlFor` is a required prop; the control is the caller's.
    <label
      data-slot="field-label"
      htmlFor={htmlFor}
      className={cn("w-fit text-sm leading-snug font-medium text-text", className)}
      {...props}
    />
  );
}

function FieldDescription({ className, ...props }: React.ComponentProps<"p">) {
  return <p data-slot="field-description" className={cn("text-sm text-text-muted", className)} {...props} />;
}

/** Renders nothing without children, so it can always be mounted. */
function FieldError({ className, children, ...props }: React.ComponentProps<"p">) {
  if (!children) return null;
  return (
    <p
      role="alert"
      data-slot="field-error"
      className={cn("text-sm font-medium text-danger", className)}
      {...props}
    >
      {children}
    </p>
  );
}

function FieldGroup({ className, ...props }: React.ComponentProps<"div">) {
  return <div data-slot="field-group" className={cn("flex w-full flex-col gap-4", className)} {...props} />;
}

export { Field, FieldDescription, FieldError, FieldGroup, FieldLabel };
