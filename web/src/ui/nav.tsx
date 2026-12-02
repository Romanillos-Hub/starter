import { cva } from "class-variance-authority";
import type * as React from "react";
import { cn } from "./cn";

/**
 * Side navigation: a list of links to the product's places. The links are
 * the router's, styled with `navLinkVariants()`; the current one is marked
 * by `data-status="active"` (TanStack Router sets it) or `aria-current="page"`.
 */
function NavList({ className, ...props }: React.ComponentProps<"ul">) {
  return <ul data-slot="nav-list" className={cn("flex flex-col gap-1", className)} {...props} />;
}

function NavSection({
  className,
  title,
  children,
  ...props
}: React.ComponentProps<"div"> & { title?: React.ReactNode }) {
  return (
    <div data-slot="nav-section" className={cn("flex flex-col gap-1", className)} {...props}>
      {title && <p className="px-3 pt-2 pb-1 text-xs font-medium text-text-muted">{title}</p>}
      {children}
    </div>
  );
}

const navLinkVariants = cva(
  "flex min-h-hit items-center gap-3 rounded-md px-3 text-sm font-medium text-text-muted transition-colors duration-fast hover:bg-subtle hover:text-text focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus data-[status=active]:bg-subtle data-[status=active]:text-text aria-[current=page]:bg-subtle aria-[current=page]:text-text [&_svg]:size-4 [&_svg]:shrink-0",
);

export { NavList, NavSection, navLinkVariants };
