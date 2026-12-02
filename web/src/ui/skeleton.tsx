import type * as React from "react";
import { cn } from "./cn";

/** A placeholder with the size of what is loading. Decorative: hidden from screen readers. */
function Skeleton({ className, ...props }: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="skeleton"
      aria-hidden="true"
      className={cn("animate-pulse rounded-md bg-subtle motion-reduce:animate-none", className)}
      {...props}
    />
  );
}

export { Skeleton };
