import { useState } from 'react'
import { Check, KeyRound, Trash2 } from 'lucide-react'
import type { VoiceProviderInfo } from '@/lib/voice'
import { cn } from '@/lib/utils'
import { ProviderLogo } from './ProviderLogo'
import { SettingsBadge, SettingsGroup, SettingsPanel } from './settingsPrimitives'

export type VoiceKeySlot =
  | 'groq'
  | 'gemini'
  | 'cartesia'
  | 'elevenlabs'
  | 'openai'
  | 'sarvam'
  | 'deepgram'
  | 'custom'

export type VoiceKeyField =
  | 'groq_api_key'
  | 'gemini_api_key'
  | 'cartesia_api_key'
  | 'elevenlabs_api_key'
  | 'openai_api_key'
  | 'sarvam_api_key'
  | 'deepgram_api_key'
  | 'custom_api_key'

export interface VoiceCloudKeyDescriptor {
  providerId: string
  slot: VoiceKeySlot
  field: VoiceKeyField
  label: string
  placeholder: string
  sharedWithLlm?: boolean
}

export function VoiceProviderSelector({
  providers,
  activeProviderId,
  keys,
  keySlotByProvider,
  saving,
  dataAttr,
  onSelect,
}: {
  providers: readonly VoiceProviderInfo[]
  activeProviderId: string
  keys: Record<VoiceKeySlot, boolean>
  keySlotByProvider: Readonly<Record<string, VoiceKeySlot>>
  saving: boolean
  dataAttr: 'tts' | 'stt'
  onSelect: (providerId: string) => void
}) {
  const activeProvider = providers.find((p) => p.id === activeProviderId) || providers[0]

  return (
    <div className="flex flex-col gap-2.5">
      <SettingsPanel>
        <div className="grid grid-cols-1 gap-px bg-[var(--border)] sm:grid-cols-2 lg:grid-cols-3">
          {providers.map((p) => {
            const active = activeProviderId === p.id
            const slot = keySlotByProvider[p.id]
            const hasKey = slot ? Boolean(keys[slot]) : false
            return (
              <button
                key={p.id}
                type="button"
                {...(dataAttr === 'tts'
                  ? { 'data-tts-provider': p.id }
                  : { 'data-stt-provider': p.id })}
                disabled={saving}
                onClick={() => onSelect(p.id)}
                className={cn(
                  'flex min-w-0 cursor-pointer flex-col gap-1 px-3.5 py-2.5 text-left transition-colors disabled:opacity-50',
                  active
                    ? 'bg-[color-mix(in_srgb,var(--accent)_9%,var(--card))]'
                    : 'bg-[var(--surface)] hover:bg-[var(--card)]',
                )}
              >
                <div className="flex items-center justify-between gap-2">
                  <span className="flex min-w-0 items-center gap-2">
                    <ProviderLogo
                      id={p.id}
                      size={14}
                      className={active ? 'text-[var(--accent)]' : 'text-[var(--muted)]'}
                    />
                    <span
                      className={cn(
                        'truncate text-[12.5px]',
                        active ? 'font-semibold text-[var(--fg)]' : 'font-medium text-[var(--fg)]/90',
                      )}
                    >
                      {p.label}
                    </span>
                  </span>
                  <span className="flex shrink-0 items-center gap-1.5">
                    {p.needs_api_key ? (
                      <span
                        className={cn(
                          'font-mono text-[9.5px] uppercase tracking-wider',
                          hasKey ? 'text-[var(--accent)]' : 'text-[var(--muted)]/70',
                        )}
                      >
                        {hasKey ? 'Key' : 'No key'}
                      </span>
                    ) : null}
                    {active ? (
                      <Check size={12.5} strokeWidth={2.5} style={{ color: 'var(--accent)' }} />
                    ) : null}
                  </span>
                </div>
                <span className="truncate font-mono text-[10.5px] text-[var(--muted)]">
                  {p.badge}
                </span>
              </button>
            )
          })}
        </div>
      </SettingsPanel>

      {activeProvider ? (
        <div className="flex flex-wrap items-center justify-between gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-3.5 py-2 text-[12px]">
          <span className="min-w-0 flex-1 text-[var(--muted)]">{activeProvider.description}</span>
          <div className="flex shrink-0 items-center gap-1.5">
            {activeProvider.supports_english ? <SettingsBadge label="EN" /> : null}
            {activeProvider.supports_tamil ? <SettingsBadge label="TA" /> : null}
            {activeProvider.free_tier_note ? (
              <SettingsBadge label={activeProvider.free_tier_note} />
            ) : null}
          </div>
        </div>
      ) : null}
    </div>
  )
}

export function VoiceApiCredentialsGroup({
  activeProviderId,
  descriptors,
  keys,
  keyPreviews,
  saving,
  onSaveKey,
  onClearKey,
}: {
  activeProviderId: string
  descriptors: readonly VoiceCloudKeyDescriptor[]
  keys: Record<VoiceKeySlot, boolean>
  keyPreviews: Partial<Record<VoiceKeySlot, string>>
  saving: boolean
  onSaveKey: (field: VoiceKeyField, value: string) => Promise<void>
  onClearKey: (slot: VoiceKeySlot) => Promise<void>
}) {
  const [drafts, setDrafts] = useState<Partial<Record<VoiceKeySlot, string>>>({})
  const [editingSlot, setEditingSlot] = useState<VoiceKeySlot | null>(null)

  const ordered = [...descriptors].sort((a, b) => {
    if (a.providerId === activeProviderId) return -1
    if (b.providerId === activeProviderId) return 1
    return 0
  })

  const configuredCount = descriptors.filter((d) => keys[d.slot]).length

  return (
    <SettingsGroup
      title="Provider API Keys"
      action={
        <SettingsBadge
          label={`${configuredCount}/${descriptors.length} configured`}
          tone={configuredCount > 0 ? 'accent' : 'neutral'}
        />
      }
    >
      <SettingsPanel>
        <div className="divide-y divide-[var(--border)]">
          {ordered.map((desc) => {
            const isActiveProvider = desc.providerId === activeProviderId
            const hasKey = Boolean(keys[desc.slot])
            const preview = keyPreviews[desc.slot]
            const draft = drafts[desc.slot] || ''
            const showInput = isActiveProvider || editingSlot === desc.slot

            return (
              <div
                key={desc.slot}
                className={cn(
                  'flex flex-col gap-2.5 px-4 py-3',
                  isActiveProvider && 'bg-[color-mix(in_srgb,var(--accent)_4%,transparent)]',
                )}
              >
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex min-w-0 items-center gap-2">
                    <ProviderLogo
                      id={desc.providerId}
                      size={14}
                      className={isActiveProvider ? 'text-[var(--accent)]' : 'text-[var(--muted)]'}
                    />
                    <span className="text-[12.5px] font-medium text-[var(--fg)]">{desc.label}</span>
                    {isActiveProvider ? <SettingsBadge label="Active" tone="accent" /> : null}
                    {desc.sharedWithLlm && hasKey ? (
                      <SettingsBadge label="Shared vault" />
                    ) : null}
                  </div>

                  <div className="flex shrink-0 items-center gap-2">
                    {hasKey ? (
                      <>
                        <span className="inline-flex items-center gap-1 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-2 py-0.5 font-mono text-[11px] text-[var(--fg)]/85">
                          <KeyRound size={10.5} className="text-[var(--accent)]" />
                          <span>{preview || 'Saved'}</span>
                        </span>
                        {!showInput ? (
                          <button
                            type="button"
                            onClick={() => setEditingSlot(desc.slot)}
                            className="z-btn z-btn-ghost z-btn-sm"
                          >
                            Update
                          </button>
                        ) : null}
                        <button
                          type="button"
                          disabled={saving}
                          onClick={() => void onClearKey(desc.slot)}
                          className="z-btn z-btn-ghost z-btn-icon h-7 w-7 text-[var(--muted)] hover:text-[var(--fg)]"
                          title={`Clear ${desc.label}`}
                        >
                          <Trash2 size={12} />
                        </button>
                      </>
                    ) : !showInput ? (
                      <button
                        type="button"
                        onClick={() => setEditingSlot(desc.slot)}
                        className="z-btn z-btn-secondary z-btn-sm"
                      >
                        Add key
                      </button>
                    ) : (
                      <span className="font-mono text-[10.5px] text-[var(--muted)]">Not set</span>
                    )}
                  </div>
                </div>

                {showInput ? (
                  <div className="flex items-center gap-2">
                    <input
                      type="password"
                      value={draft}
                      onChange={(e) =>
                        setDrafts((prev) => ({ ...prev, [desc.slot]: e.target.value }))
                      }
                      onKeyDown={(e) => {
                        if (e.key === 'Enter' && draft.trim() && !saving) {
                          void onSaveKey(desc.field, draft.trim()).then(() => {
                            setDrafts((prev) => ({ ...prev, [desc.slot]: '' }))
                            setEditingSlot(null)
                          })
                        }
                      }}
                      placeholder={hasKey ? 'Paste new key to replace saved' : desc.placeholder}
                      className="h-8.5 min-w-0 flex-1 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-2.5 font-mono text-[12px] text-[var(--fg)] placeholder:text-[var(--muted)]/60 focus:border-[var(--accent)] focus:outline-none"
                    />
                    <button
                      type="button"
                      disabled={saving || !draft.trim()}
                      onClick={() => {
                        void onSaveKey(desc.field, draft.trim()).then(() => {
                          setDrafts((prev) => ({ ...prev, [desc.slot]: '' }))
                          setEditingSlot(null)
                        })
                      }}
                      className="z-btn z-btn-primary z-btn-sm h-8.5 shrink-0"
                    >
                      Save
                    </button>
                  </div>
                ) : null}
              </div>
            )
          })}
        </div>
      </SettingsPanel>
    </SettingsGroup>
  )
}
