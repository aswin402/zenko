export { ComposerActionDrawer } from '@/components/chat/composer-drawer/ComposerActionDrawer'
export type { ComposerActionDrawerProps } from '@/components/chat/composer-drawer/ComposerActionDrawer'
export {
  DRAWER_SLOT_ORDER,
  DRAWER_SLOT_REGISTRY,
  classifyDrawerErrorKind,
  computeActiveDrawerSlots,
  filterActiveDrawerWorkers,
  hasAnyActiveComposerDrawerSlot,
  resolveApprovalDrawerVariant,
  resolveClarificationDrawerVariant,
  resolvePlanGateDrawerVariant,
  resolveQueueBranchDrawerVariant,
  resolveRecoveryDrawerVariant,
  resolveWorkersDrawerVariant,
} from '@/components/chat/composer-drawer/registry'
export type {
  ApprovalDrawerVariant,
  ClarificationDrawerVariant,
  ComposerDrawerData,
  ComposerDrawerSlotId,
  DrawerSlotSpec,
  LiveTurnErrorState,
  PlanGateDrawerVariant,
  QueueBranchDrawerVariant,
  RecoveryDrawerVariant,
  StoppedRunState,
  WorkersDrawerVariant,
} from '@/components/chat/composer-drawer/registry'
export {
  computeNextDrawerState,
  createInitialDrawerState,
  drawerSelectSlot,
  drawerToggleExpanded,
  resolveVisibleDrawerSlot,
} from '@/components/chat/composer-drawer/state'
export type { DrawerMachineState } from '@/components/chat/composer-drawer/state'
