import { Button as ButtonPrimitive } from "@base-ui/react/button";
import { cva, type VariantProps } from "class-variance-authority";
import { LoaderCircleIcon } from "lucide-react";
import { cn } from "./cn";

// The visible height is the brand's control height; the `after` layer widens
// the pointer target to the brand's minimum hit size without moving layout.
// Each variant sets its own border colour, never on top of a base one: a
// router link styled with `buttonVariants()` gets the classes without
// `cn()`'s merging, and two border colours would be decided by CSS order.
const buttonVariants = cva(
  "relative inline-flex shrink-0 items-center justify-center rounded-md border text-sm font-medium whitespace-nowrap transition-colors duration-fast select-none after:absolute after:inset-x-0 after:top-1/2 after:h-hit after:-translate-y-1/2 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus disabled:pointer-events-none disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4",
  {
    variants: {
      variant: {
        primary: "border-transparent bg-primary text-on-primary hover:bg-primary-hover",
        secondary: "border-transparent bg-subtle text-text hover:bg-border",
        outline: "border-border-strong bg-surface text-text hover:bg-subtle",
        ghost: "border-transparent text-text hover:bg-subtle",
        // A border and not a faded background: fading takes the label below AA.
        danger: "border-transparent bg-danger text-on-danger hover:border-text",
        link: "border-transparent text-link underline underline-offset-4 hover:text-primary-hover",
      },
      size: {
        default: "h-control gap-2 px-4",
        sm: "h-8 gap-1.5 px-3",
        icon: "size-control",
      },
    },
    defaultVariants: { variant: "primary", size: "default" },
  },
);

/**
 * `pending`: the action is under way (a request, then the page it leads to).
 * The button is disabled, says so to assistive technology (`aria-busy`) and
 * shows a spinner before its label; pass the in-progress label as children
 * ("Entrando…"). Keep it pending until what follows is on screen, not just
 * until the request answers: a button that comes back to life for a moment
 * before the next page invites a second submit.
 */
function Button({
  className,
  variant,
  size,
  pending = false,
  disabled,
  children,
  ...props
}: ButtonPrimitive.Props & VariantProps<typeof buttonVariants> & { pending?: boolean }) {
  return (
    <ButtonPrimitive
      data-slot="button"
      className={cn(buttonVariants({ variant, size }), className)}
      disabled={pending || disabled}
      aria-busy={pending || undefined}
      {...props}
    >
      {pending && <LoaderCircleIcon aria-hidden="true" className="animate-spin motion-reduce:animate-none" />}
      {children}
    </ButtonPrimitive>
  );
}

export { Button, buttonVariants };
