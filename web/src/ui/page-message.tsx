import { cva, type VariantProps } from "class-variance-authority";
import type * as React from "react";
import { cn } from "./cn";

const pageMessageVariants = cva("grid place-items-center p-4", {
  variants: {
    size: {
      /** The whole page: not found, not allowed, something failed. It is the page's <main>. */
      page: "min-h-dvh",
      /** Inside the shell, which already has a <main>: a thing that was not found. */
      region: "py-16",
    },
  },
  defaultVariants: { size: "page" },
});

/**
 * A page, or the content area of one, that says one thing: not found, not
 * allowed, something failed, nothing here yet. One `h1`, a sentence, and the
 * way out.
 */
function PageMessage({
  title,
  children,
  action,
  className,
  size,
  ...props
}: Omit<React.ComponentProps<"main">, "title"> &
  VariantProps<typeof pageMessageVariants> & { title: React.ReactNode; action?: React.ReactNode }) {
  const Tag = size === "region" ? "section" : "main";
  return (
    <Tag data-slot="page-message" className={cn(pageMessageVariants({ size }), className)} {...props}>
      <div className="flex max-w-md flex-col items-center gap-4 text-center">
        <h1 className="font-display text-2xl leading-tight font-bold tracking-display">{title}</h1>
        <div className="text-text-muted">{children}</div>
        {action}
      </div>
    </Tag>
  );
}

export { PageMessage };
