"use client"

// Radix variant of registry/ui/menu.tsx, written by hand: Radix needs SubContent for nested
// lists and closes on every select, while Base UI keeps checkbox and radio items open and takes
// `closeOnClick`. Same exports, props and look as the Base UI version.

import { DropdownMenu as MenuPrimitive } from "radix-ui"
import * as React from "react"
import { motion, useReducedMotion } from "motion/react"
import { popupSurface } from "@/components/ui/chatcn/popover"
import { CheckIcon, ChevronRightIcon } from "@/lib/chatcn-icons"
import { resolveMenuOpenMotion, resolveMenuTransformOrigin } from "@/lib/menu-motion"
import { cn } from "@/lib/utils"

/* -------------------------------------------------------------------------------------------------
 * Geometry: a 12 px container with 4 px padding holds 8 px items, so the radii stay concentric.
 * Highlight is instant: menus are used too often for an animated hover.
 * -----------------------------------------------------------------------------------------------*/

const item = cn(
  "group/menu-item rounded-chatcn-md relative flex min-h-8 w-full cursor-default items-center gap-2 px-2 py-1.5",
  "chatcn-text-14 text-chatcn-fg text-start outline-none select-none",
  "data-[highlighted]:bg-chatcn-fill-hover data-[state=open]:bg-chatcn-fill",
  "data-[disabled]:pointer-events-none data-[disabled]:opacity-50",
  "[&>svg]:text-chatcn-fg-subtle data-[highlighted]:[&>svg]:text-chatcn-fg [&_svg]:pointer-events-none [&_svg]:size-4 [&_svg]:shrink-0",
  "pointer-coarse:min-h-11",
)

/* -------------------------------------------------------------------------------------------------
 * Root and trigger
 * -----------------------------------------------------------------------------------------------*/

/** Root. Controlled with `open` and `onOpenChange`, or uncontrolled. Modal by default. */
function Menu(props: React.ComponentProps<typeof MenuPrimitive.Root>) {
  return <MenuPrimitive.Root {...props} />
}

/** The button that opens the menu. Pass `asChild` to use your own element. */
function MenuTrigger(props: React.ComponentProps<typeof MenuPrimitive.Trigger>) {
  return <MenuPrimitive.Trigger data-slot="menu-trigger" {...props} />
}

/* -------------------------------------------------------------------------------------------------
 * Content
 * -----------------------------------------------------------------------------------------------*/

interface MenuContentProps
  extends Omit<React.ComponentProps<typeof MenuPrimitive.Content>, "side"> {
  /** Default `bottom`. Flips when there is no room. Submenus always open at the inline end. */
  side?: "top" | "right" | "bottom" | "left" | "inline-end"
  /** Default `start`, so the menu lines up with the trigger's leading edge. */
  align?: React.ComponentProps<typeof MenuPrimitive.Content>["align"]
  /** Gap to the trigger in px. Default 6. */
  sideOffset?: React.ComponentProps<typeof MenuPrimitive.Content>["sideOffset"]
  alignOffset?: React.ComponentProps<typeof MenuPrimitive.Content>["alignOffset"]
  container?: React.ComponentProps<typeof MenuPrimitive.Portal>["container"]
}

/** The floating list. Portalled, positioned and at least as wide as its trigger. */
function MenuContent({
  side = "bottom",
  align = "start",
  sideOffset = 6,
  alignOffset = 0,
  container,
  className,
  style,
  children,
  ...props
}: MenuContentProps) {
  const reducedMotion = useReducedMotion() === true
  const { ["data-composer-menu-anim" as keyof typeof props]: explicitMenuAnimRaw, ...restProps } =
    props
  const explicitMenuAnim = explicitMenuAnimRaw as string | undefined
  const globalMenuAnim =
    typeof document !== "undefined" ? document.documentElement.dataset.menuOpenAnim : undefined
  const resolvedMenuAnim = explicitMenuAnim || globalMenuAnim || "transitions_dropdown"
  const resolvedSide = side === "inline-end" ? "right" : side
  const motionSpec = React.useMemo(
    () => resolveMenuOpenMotion(resolvedMenuAnim, resolvedSide, reducedMotion),
    [resolvedMenuAnim, resolvedSide, reducedMotion],
  )
  const origin = resolveMenuTransformOrigin(resolvedSide, align)
  return (
    <MenuPrimitive.Portal container={container}>
      <MenuPrimitive.Content
        loop
        collisionPadding={12}
        side={resolvedSide}
        align={align}
        sideOffset={sideOffset}
        alignOffset={alignOffset}
        className="z-[90] outline-none"
        {...restProps}
      >
        <motion.div
          key={resolvedMenuAnim}
          data-slot="menu-content"
          data-composer-menu-anim={resolvedMenuAnim}
          data-motion-driven="true"
          initial={motionSpec.initial}
          animate={motionSpec.animate}
          transition={motionSpec.transition}
          style={{
            transformOrigin: `var(--radix-popper-transform-origin, ${origin})`,
            willChange: resolvedMenuAnim === "instant" ? undefined : "transform, opacity, filter",
            ...style,
          }}
          className={cn(
            "outline-none",
            popupSurface,
            "min-w-[max(11rem,var(--radix-dropdown-menu-trigger-width))] overflow-y-auto p-1",
            className,
          )}
        >
          {children}
        </motion.div>
      </MenuPrimitive.Content>
    </MenuPrimitive.Portal>
  )
}

/** Base UI `closeOnClick`: Radix closes on select unless the select event is prevented. */
function selectHandler(closeOnClick: boolean, onSelect?: (event: Event) => void) {
  return (event: Event) => {
    onSelect?.(event)
    if (!closeOnClick) event.preventDefault()
  }
}

/* -------------------------------------------------------------------------------------------------
 * Items
 * -----------------------------------------------------------------------------------------------*/

interface MenuItemProps extends React.ComponentProps<typeof MenuPrimitive.Item> {
  /** Indent the label to line up with items that have an icon. */
  inset?: boolean
  /** Close the menu when the item is chosen. Default `true`. */
  closeOnClick?: boolean
}

/** An action. Put an icon first and a `MenuShortcut` last; both are styled for you. */
function MenuItem({ className, inset, closeOnClick = true, onSelect, ...props }: MenuItemProps) {
  return (
    <MenuPrimitive.Item
      data-slot="menu-item"
      className={cn(item, inset && "ps-8", className)}
      onSelect={selectHandler(closeOnClick, onSelect)}
      {...props}
    />
  )
}

/** Reserved slot at the end of the row, so checking an item never shifts its label. */
function IndicatorSlot({ children }: { children: React.ReactNode }) {
  return (
    <span aria-hidden="true" className="ms-auto grid size-4 shrink-0 place-items-center ps-1">
      {children}
    </span>
  )
}

/** A toggle. The check sits at the end of the row. */
function MenuCheckboxItem({
  className,
  children,
  closeOnClick = false,
  onSelect,
  ...props
}: React.ComponentProps<typeof MenuPrimitive.CheckboxItem> & {
  children?: React.ReactNode
  /** Close the menu when toggled. Default `false`. */
  closeOnClick?: boolean
}) {
  return (
    <MenuPrimitive.CheckboxItem
      data-slot="menu-checkbox-item"
      className={cn(item, className)}
      onSelect={selectHandler(closeOnClick, onSelect)}
      {...props}
    >
      {children}
      <IndicatorSlot>
        <MenuPrimitive.ItemIndicator className="text-chatcn-fg grid place-items-center">
          <CheckIcon />
        </MenuPrimitive.ItemIndicator>
      </IndicatorSlot>
    </MenuPrimitive.CheckboxItem>
  )
}

/** Groups radio items. Controlled with `value` and `onValueChange`. */
function MenuRadioGroup(props: React.ComponentProps<typeof MenuPrimitive.RadioGroup>) {
  return <MenuPrimitive.RadioGroup data-slot="menu-radio-group" {...props} />
}

/** One choice of a radio group. The check sits at the end of the row. */
function MenuRadioItem({
  className,
  children,
  closeOnClick = false,
  onSelect,
  ...props
}: React.ComponentProps<typeof MenuPrimitive.RadioItem> & {
  children?: React.ReactNode
  /** Close the menu when chosen. Default `false`. */
  closeOnClick?: boolean
}) {
  return (
    <MenuPrimitive.RadioItem
      data-slot="menu-radio-item"
      className={cn(item, className)}
      onSelect={selectHandler(closeOnClick, onSelect)}
      {...props}
    >
      {children}
      <IndicatorSlot>
        <MenuPrimitive.ItemIndicator className="text-chatcn-fg grid place-items-center">
          <CheckIcon />
        </MenuPrimitive.ItemIndicator>
      </IndicatorSlot>
    </MenuPrimitive.RadioItem>
  )
}

/* -------------------------------------------------------------------------------------------------
 * Structure
 * -----------------------------------------------------------------------------------------------*/

function MenuGroup(props: React.ComponentProps<typeof MenuPrimitive.Group>) {
  return <MenuPrimitive.Group data-slot="menu-group" {...props} />
}

/** Names the group it sits in. Must be inside a `MenuGroup` or `MenuRadioGroup`. Sentence case. */
function MenuLabel({ className, ...props }: React.ComponentProps<typeof MenuPrimitive.Label>) {
  return (
    <MenuPrimitive.Label
      data-slot="menu-label"
      className={cn(
        "chatcn-text-12 text-chatcn-fg-subtle flex h-7 items-center gap-1.5 px-2 font-medium select-none",
        "[&_svg]:size-3.5",
        className,
      )}
      {...props}
    />
  )
}

function MenuSeparator({
  className,
  ...props
}: React.ComponentProps<typeof MenuPrimitive.Separator>) {
  return (
    <MenuPrimitive.Separator
      data-slot="menu-separator"
      className={cn("bg-chatcn-border -mx-1 my-1 h-px", className)}
      {...props}
    />
  )
}

/** Shortcut hint at the end of an item, for example `⌘K`. Decorative: the item stays the name. */
function MenuShortcut({ className, ...props }: React.ComponentProps<"span">) {
  return (
    <span
      data-slot="menu-shortcut"
      aria-hidden="true"
      className={cn("chatcn-text-12 text-chatcn-fg-subtle ms-auto ps-3 tabular-nums", className)}
      {...props}
    />
  )
}

/* -------------------------------------------------------------------------------------------------
 * Submenu
 * -----------------------------------------------------------------------------------------------*/

/** Wraps a `MenuSubTrigger` and a `MenuSubContent`. */
function MenuSub(props: React.ComponentProps<typeof MenuPrimitive.Sub>) {
  return <MenuPrimitive.Sub {...props} />
}

function MenuSubTrigger({
  className,
  children,
  ...props
}: React.ComponentProps<typeof MenuPrimitive.SubTrigger> & { children?: React.ReactNode }) {
  return (
    <MenuPrimitive.SubTrigger
      data-slot="menu-sub-trigger"
      className={cn(item, className)}
      {...props}
    >
      {children}
      <ChevronRightIcon
        aria-hidden="true"
        className="text-chatcn-fg-subtle ms-auto size-4 shrink-0 ps-0.5 rtl:-scale-x-100"
      />
    </MenuPrimitive.SubTrigger>
  )
}

/**
 * The nested list. Opens beside its trigger with the first item level with the trigger row.
 */
function MenuSubContent({
  side: _side,
  align: _align,
  sideOffset = 2,
  alignOffset = -4,
  container,
  className,
  style,
  children,
  ...props
}: MenuContentProps) {
  const reducedMotion = useReducedMotion() === true
  const { ["data-composer-menu-anim" as keyof typeof props]: explicitMenuAnimRaw, ...restProps } =
    props
  const explicitMenuAnim = explicitMenuAnimRaw as string | undefined
  const globalMenuAnim =
    typeof document !== "undefined" ? document.documentElement.dataset.menuOpenAnim : undefined
  const resolvedMenuAnim = explicitMenuAnim || globalMenuAnim || "transitions_dropdown"
  const motionSpec = React.useMemo(
    () => resolveMenuOpenMotion(resolvedMenuAnim, "right", reducedMotion),
    [resolvedMenuAnim, reducedMotion],
  )
  // Radix places submenus at the inline end of their trigger (left in RTL) and aligns them to
  // its start, which is what the Base UI version asks for.
  return (
    <MenuPrimitive.Portal container={container}>
      <MenuPrimitive.SubContent
        asChild
        loop
        collisionPadding={5}
        sideOffset={sideOffset}
        alignOffset={alignOffset}
        {...restProps}
      >
        <motion.div
          data-slot="menu-content"
          data-composer-menu-anim={resolvedMenuAnim}
          data-motion-driven="true"
          initial={motionSpec.initial}
          animate={motionSpec.animate}
          transition={motionSpec.transition}
          style={{
            transformOrigin: "var(--radix-popper-transform-origin, 0% 0%)",
            willChange: resolvedMenuAnim === "instant" ? undefined : "transform, opacity, filter",
            ...style,
          }}
          className={cn(
            "z-[90] outline-none",
            popupSurface,
            "min-w-[max(11rem,var(--radix-dropdown-menu-trigger-width))] overflow-y-auto p-1",
            className,
          )}
        >
          {children}
        </motion.div>
      </MenuPrimitive.SubContent>
    </MenuPrimitive.Portal>
  )
}

export type { MenuContentProps, MenuItemProps }
export {
  Menu,
  MenuCheckboxItem,
  MenuContent,
  MenuGroup,
  MenuItem,
  MenuLabel,
  MenuRadioGroup,
  MenuRadioItem,
  MenuSeparator,
  MenuShortcut,
  MenuSub,
  MenuSubContent,
  MenuSubTrigger,
  MenuTrigger,
}
