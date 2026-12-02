import { cva, type VariantProps } from "class-variance-authority";
import type * as React from "react";
import { cn } from "./cn";

// A badge always contains the word for its state; the tone only supports it.
const badgeVariants = cva(
  "inline-flex h-6 w-fit shrink-0 items-center gap-1 rounded-full border px-2.5 text-xs font-medium whitespace-nowrap [&>svg]:size-3",
  {
    variants: {
      tone: {
        neutral: "border-border bg-subtle text-text",
        info: "border-transparent bg-info-subtle text-text",
        success: "border-transparent bg-success-subtle text-text",
        warning: "border-transparent bg-warning-subtle text-text",
        danger: "border-transparent bg-danger-subtle text-text",
        accent: "border-transparent bg-accent-subtle text-text",
      },
    },
    defaultVariants: { tone: "neutral" },
  },
);

function Badge({
  className,
  tone,
  ...props
}: React.ComponentProps<"span"> & VariantProps<typeof badgeVariants>) {
  return (
    <span
      data-slot="badge"
      data-tone={tone ?? "neutral"}
      className={cn(badgeVariants({ tone }), className)}
      {...props}
    />
  );
}

export { Badge, badgeVariants };
