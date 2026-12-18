import {
  DRAWER_SLOT_REGISTRY,
  type ComposerDrawerSlotId,
} from '@/components/chat/composer-drawer/registry'

export interface DrawerMachineState {
  /** User-selected tab override when 2+ slots are active; cleared on preemption or slot exit. */
  readonly pinnedSlot: ComposerDrawerSlotId | null
  /** Current body expansion state. */
  readonly expanded: boolean
  /**
   * Snapshot of whether the drawer was collapsed prior to an automatic blocking preemption
   * (e.g. Todos collapsed -> Approval arrives -> auto-expands -> Approval resolves -> restores).
   */
  readonly savedCollapsedBeforeBlocking: boolean | null
  /** Previously active slots in priority order for edge-triggered preemption detection. */
  readonly prevActiveSlots: readonly ComposerDrawerSlotId[]
}

export function createInitialDrawerState(
  initialSlot: ComposerDrawerSlotId | null = null,
  initialExpanded = true,
): DrawerMachineState {
  return {
    pinnedSlot: initialSlot,
    expanded: initialExpanded,
    savedCollapsedBeforeBlocking: null,
    prevActiveSlots: [],
  }
}

function hasAnyBlocking(slots: readonly ComposerDrawerSlotId[]): boolean {
  return slots.some((id) => DRAWER_SLOT_REGISTRY[id].blocking)
}

function slotPriority(id: ComposerDrawerSlotId): number {
  return DRAWER_SLOT_REGISTRY[id].priority
}

/**
 * Pure deterministic priority-stack transition function.
 *
 * Rules:
 * 1. Idle (0 active slots): resets pinned slot & preemption snapshot cleanly.
 * 2. Edge-triggered preemption: whenever a NEW slot activates with higher priority
 *    than the currently visible slot (or any new blocking slot activates), focus moves
 *    immediately to the highest-priority active slot.
 * 3. Blocking auto-expand & auto-restore: if a blocking slot activates while the drawer
 *    was collapsed (and `autoExpandBlocking` is enabled), remember the collapsed state,
 *    auto-expand for the blocking prompt, and restore once all blocking slots clear.
 * 4. Manual peek preservation: if the user explicitly clicks `[Tasks 2/5]` while an
 *    approval is active, keep their peek active until that slot ends or a NEW blocking
 *    request arrives.
 */
export function computeNextDrawerState(
  prev: DrawerMachineState,
  activeSlots: readonly ComposerDrawerSlotId[],
  autoExpandBlocking: boolean,
): DrawerMachineState {
  if (activeSlots.length === 0) {
    if (
      prev.prevActiveSlots.length === 0 &&
      prev.pinnedSlot === null &&
      prev.savedCollapsedBeforeBlocking === null
    ) {
      return prev
    }
    return {
      pinnedSlot: null,
      expanded: prev.savedCollapsedBeforeBlocking !== null ? !prev.savedCollapsedBeforeBlocking : prev.expanded,
      savedCollapsedBeforeBlocking: null,
      prevActiveSlots: [],
    }
  }

  const prevSet = new Set(prev.prevActiveSlots)
  const activeSet = new Set(activeSlots)
  const newlyAdded = activeSlots.filter((id) => !prevSet.has(id))

  const prevEffectiveSlot =
    prev.pinnedSlot && prevSet.has(prev.pinnedSlot)
      ? prev.pinnedSlot
      : prev.prevActiveSlots[0] ?? null

  const newlyBlocking = newlyAdded.some((id) => DRAWER_SLOT_REGISTRY[id].blocking)
  const newlyHigherPriority =
    prevEffectiveSlot !== null &&
    newlyAdded.some((id) => slotPriority(id) < slotPriority(prevEffectiveSlot))
  const newlyAutoExpand = newlyAdded.some((id) => DRAWER_SLOT_REGISTRY[id].autoExpand)

  const hadBlockingBefore = hasAnyBlocking(prev.prevActiveSlots)
  const hasBlockingNow = hasAnyBlocking(activeSlots)

  let nextPinned: ComposerDrawerSlotId | null =
    prev.pinnedSlot && activeSet.has(prev.pinnedSlot) ? prev.pinnedSlot : null
  let nextExpanded = prev.expanded
  let nextSavedCollapsed = prev.savedCollapsedBeforeBlocking

  if (newlyBlocking || newlyHigherPriority) {
    nextPinned = null
  }

  if (autoExpandBlocking && newlyBlocking) {
    if (!hadBlockingBefore && nextSavedCollapsed === null) {
      nextSavedCollapsed = !prev.expanded
    }
    nextExpanded = true
  } else if (newlyAutoExpand && prev.prevActiveSlots.length === 0) {
    nextExpanded = true
  } else if (!hasBlockingNow && hadBlockingBefore && nextSavedCollapsed !== null) {
    nextExpanded = !nextSavedCollapsed
    nextSavedCollapsed = null
  }

  const slotsUnchanged =
    prev.prevActiveSlots.length === activeSlots.length &&
    prev.prevActiveSlots.every((id, i) => id === activeSlots[i])

  if (
    slotsUnchanged &&
    nextPinned === prev.pinnedSlot &&
    nextExpanded === prev.expanded &&
    nextSavedCollapsed === prev.savedCollapsedBeforeBlocking
  ) {
    return prev
  }

  return {
    pinnedSlot: nextPinned,
    expanded: nextExpanded,
    savedCollapsedBeforeBlocking: nextSavedCollapsed,
    prevActiveSlots: activeSlots,
  }
}

export function resolveVisibleDrawerSlot(
  state: DrawerMachineState,
  activeSlots: readonly ComposerDrawerSlotId[],
): ComposerDrawerSlotId | null {
  if (activeSlots.length === 0) return null
  if (state.pinnedSlot && activeSlots.includes(state.pinnedSlot)) {
    return state.pinnedSlot
  }
  return activeSlots[0] ?? null
}

export function drawerSelectSlot(
  state: DrawerMachineState,
  slotId: ComposerDrawerSlotId,
): DrawerMachineState {
  return {
    ...state,
    pinnedSlot: slotId,
    expanded: true,
  }
}

export function drawerToggleExpanded(state: DrawerMachineState): DrawerMachineState {
  return {
    ...state,
    expanded: !state.expanded,
    // Explicit user collapse/expand supersedes an older pre-blocking restore snapshot.
    savedCollapsedBeforeBlocking: null,
  }
}
