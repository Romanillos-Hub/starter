import { ChevronDownIcon } from "lucide-react";
import type * as React from "react";
import { cn } from "./cn";

/** A short, closed list of options, with the system's own menu (best on a phone). Same look as `Input`. */
function NativeSelect({ className, children, ...props }: React.ComponentProps<"select">) {
  return (
    <span data-slot="native-select" className={cn("relative flex w-full", className)}>
      <select
        className="h-control w-full min-w-0 appearance-none rounded-md border border-border-strong bg-surface pr-9 pl-3 text-base text-text transition-colors duration-fast focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus disabled:cursor-not-allowed disabled:opacity-50 aria-invalid:border-danger"
        {...props}
      >
        {children}
      </select>
      <ChevronDownIcon
        aria-hidden="true"
        className="pointer-events-none absolute top-1/2 right-3 size-4 -translate-y-1/2 text-text-muted"
      />
    </span>
  );
}

export { NativeSelect };
