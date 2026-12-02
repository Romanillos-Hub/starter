import { cva, type VariantProps } from "class-variance-authority";
import type * as React from "react";
import { cn } from "./cn";

// Status colour never carries the meaning alone: put an icon or a title that
// says what happened next to it.
const alertVariants = cva(
  "grid w-full gap-1 rounded-md border px-4 py-3 text-sm text-text has-[>svg]:grid-cols-[auto_1fr] has-[>svg]:gap-x-3 [&>svg]:row-span-2 [&>svg]:size-4 [&>svg]:translate-y-0.5",
  {
    variants: {
      tone: {
        info: "border-info bg-info-subtle [&>svg]:text-info",
        success: "border-success bg-success-subtle [&>svg]:text-success",
        warning: "border-warning bg-warning-subtle [&>svg]:text-warning",
        danger: "border-danger bg-danger-subtle [&>svg]:text-danger",
      },
    },
    defaultVariants: { tone: "info" },
  },
);

/**
 * `role="alert"` interrupts a screen reader: right for an error that just
 * happened. For a message that is simply part of the page, pass
 * `role="status"`.
 */
function Alert({
  className,
  tone,
  role = "alert",
  ...props
}: React.ComponentProps<"div"> & VariantProps<typeof alertVariants>) {
  return (
    <div
      data-slot="alert"
      data-tone={tone ?? "info"}
      role={role}
      className={cn(alertVariants({ tone }), className)}
      {...props}
    />
  );
}

function AlertTitle({ className, ...props }: React.ComponentProps<"div">) {
  return <div data-slot="alert-title" className={cn("font-medium", className)} {...props} />;
}

function AlertDescription({ className, ...props }: React.ComponentProps<"div">) {
  return <div data-slot="alert-description" className={cn("text-sm text-text", className)} {...props} />;
}

export { Alert, AlertDescription, AlertTitle };
