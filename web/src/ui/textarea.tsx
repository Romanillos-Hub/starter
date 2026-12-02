import type * as React from "react";
import { cn } from "./cn";

/** Several lines of text. Grows with its content; same look as `Input`. */
function Textarea({ className, ...props }: React.ComponentProps<"textarea">) {
  return (
    <textarea
      data-slot="textarea"
      className={cn(
        // text-base, never smaller: iOS zooms the page on focus below 16px.
        "field-sizing-content min-h-32 w-full min-w-0 rounded-md border border-border-strong bg-surface px-3 py-2 text-base text-text transition-colors duration-fast placeholder:text-text-muted focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus disabled:cursor-not-allowed disabled:opacity-50 aria-invalid:border-danger",
        className,
      )}
      {...props}
    />
  );
}

export { Textarea };
