import type * as React from "react";
import { cn } from "./cn";

/**
 * How far something has got: the native `<progress>`, so screen readers
 * announce it with no ARIA to keep in sync, and no inline style (the
 * security policy allows none). Pass `label` for its accessible name.
 * Without `value` it is indeterminate.
 */
function Progress({
  className,
  label,
  ...props
}: Omit<React.ComponentProps<"progress">, "children"> & { label: string }) {
  return (
    <progress
      data-slot="progress"
      aria-label={label}
      max={100}
      className={cn(
        "h-2 w-full appearance-none overflow-hidden rounded-full bg-subtle [&::-moz-progress-bar]:bg-primary [&::-webkit-progress-bar]:bg-subtle [&::-webkit-progress-value]:bg-primary [&::-webkit-progress-value]:transition-all",
        className,
      )}
      {...props}
    />
  );
}

export { Progress };
