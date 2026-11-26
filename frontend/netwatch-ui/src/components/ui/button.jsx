import * as React from "react"
import { Slot } from "@radix-ui/react-slot"
import { cva } from "class-variance-authority";
import { cn } from "@/lib/utils"

const buttonVariants = cva(
  "inline-flex min-h-9 items-center justify-center gap-2 whitespace-nowrap rounded-sm text-sm font-medium transition-all duration-150 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-nw-primary focus-visible:ring-offset-1 focus-visible:ring-offset-nw-surface disabled:pointer-events-none disabled:opacity-40 [&_svg]:pointer-events-none [&_svg]:size-4 [&_svg]:shrink-0 active:scale-[0.98]",
  {
    variants: {
      variant: {
        default:
          "bg-nw-primary text-white shadow-nw-primary hover:bg-nw-primary-dim border border-transparent",
        destructive:
          "bg-nw-danger/15 text-nw-danger border border-nw-danger/20 hover:bg-nw-danger/25",
        outline:
          "border border-nw-border bg-transparent text-nw-text hover:bg-white/5 hover:border-nw-border-strong",
        secondary:
          "bg-white/5 text-nw-text border border-nw-border hover:bg-white/10 hover:border-nw-border-strong",
        ghost:
          "bg-transparent text-nw-text-secondary hover:bg-white/5 hover:text-nw-text border border-transparent",
        link:
          "text-nw-primary underline-offset-4 hover:underline p-0 h-auto",
        premium:
          "bg-gradient-to-br from-nw-primary to-nw-primary-dim text-white shadow-nw-primary hover:opacity-90 border-none",
      },
      size: {
        default: "h-9 px-4 py-2",
        sm:      "h-8 rounded-sm px-3 text-xs",
        lg:      "h-10 rounded-md px-6",
        icon:    "h-9 w-9 p-0",
      },
    },
    defaultVariants: {
      variant: "default",
      size: "default",
    },
  }
)

const Button = React.forwardRef(({ className, variant, size, asChild = false, ...props }, ref) => {
  const Comp = asChild ? Slot : "button"
  return (
    <Comp
      className={cn(buttonVariants({ variant, size, className }))}
      ref={ref}
      {...props} />
  );
})
Button.displayName = "Button"

export { Button, buttonVariants }
