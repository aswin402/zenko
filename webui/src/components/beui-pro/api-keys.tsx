"use client";

import { useCallback, useEffect, useState } from "react";
import { AnimatePresence, motion, useReducedMotion } from "motion/react";
import {
  Check,
  Copy,
  Eye,
  EyeOff,
  KeyRound,
  Plus,
  RefreshCw,
  ShieldCheck,
  Trash2,
  X,
} from "lucide-react";
import { api } from "@/lib/api";
import type { VaultKeyEntry } from "@/lib/types";
import { cn } from "@/lib/utils";

/**
 * BeUI Pro-inspired API Keys Manager for Zenko Dashboard (`zenko_vault`).
 * Lists provider, search, gateway & custom encrypted secret slots with safe masked
 * previews (zero plaintext leaks), inline Add/Rotate, provider Verify, and Revoke.
 */

const CATEGORY_LABEL: Record<VaultKeyEntry["category"], string> = {
  provider: "Provider",
  search: "Search",
  gateway: "Gateway",
  custom: "Custom",
};

export function BeuiApiKeysManager({
  compact = false,
  onVaultChanged,
  className,
}: {
  compact?: boolean;
  onVaultChanged?: () => void;
  className?: string;
}) {
  const reduced = useReducedMotion() === true;
  const [keys, setKeys] = useState<VaultKeyEntry[]>([]);
  const [loading, setLoading] = useState(false);
  const [editingSlot, setEditingSlot] = useState<string | null>(null);
  const [addingCustom, setAddingCustom] = useState(false);
  const [customSlot, setCustomSlot] = useState("");
  const [secretInput, setSecretInput] = useState("");
  const [revealInput, setRevealInput] = useState(false);
  const [saving, setSaving] = useState(false);
  const [verifyingSlot, setVerifyingSlot] = useState<string | null>(null);
  const [copiedSlot, setCopiedSlot] = useState<string | null>(null);
  const [statusNote, setStatusNote] = useState<{ kind: "ok" | "err"; text: string } | null>(null);

  const loadKeys = useCallback(async () => {
    if (compact) return;
    setLoading(true);
    try {
      const res = await api<{ keys: VaultKeyEntry[] }>("/api/vault/keys");
      setKeys(res.keys || []);
    } catch {
      /* ignore transient fetch errors */
    } finally {
      setLoading(false);
    }
  }, [compact]);

  useEffect(() => {
    loadKeys();
  }, [loadKeys]);

  const previewKeys: VaultKeyEntry[] = compact
    ? [
        {
          slot: "openrouter_api_key",
          label: "OpenRouter",
          description: "Unified frontier & open-weight routing",
          category: "provider",
          provider_id: "openrouter",
          configured: true,
          active: true,
          masked_preview: "sk-o••••8a2f",
        },
        {
          slot: "minimax_api_key",
          label: "MiniMax",
          description: "High-speed reasoning & coding dialect",
          category: "provider",
          provider_id: "minimax",
          configured: true,
          active: false,
          masked_preview: "sk-c••••4d19",
        },
        {
          slot: "telegram_bot_token",
          label: "Telegram Bot",
          description: "24/7 mobile bot gateway",
          category: "gateway",
          provider_id: null,
          configured: false,
          active: false,
          masked_preview: null,
        },
      ]
    : keys;

  const configuredCount = previewKeys.filter((k) => k.configured).length;

  const handleSave = async (slot: string) => {
    const cleanSlot = slot.trim();
    const cleanVal = secretInput.trim();
    if (!cleanSlot || !cleanVal || compact) return;
    setSaving(true);
    setStatusNote(null);
    try {
      const res = await api<{ ok: boolean; keys: VaultKeyEntry[] }>("/api/vault/keys", {
        method: "POST",
        body: JSON.stringify({ slot: cleanSlot, value: cleanVal }),
      });
      setKeys(res.keys || []);
      setEditingSlot(null);
      setAddingCustom(false);
      setCustomSlot("");
      setSecretInput("");
      setRevealInput(false);
      setStatusNote({ kind: "ok", text: `Encrypted and saved ${cleanSlot} in zenko_vault.` });
      onVaultChanged?.();
    } catch (e: any) {
      setStatusNote({ kind: "err", text: e?.message || "Failed to save key" });
    } finally {
      setSaving(false);
    }
  };

  const handleDelete = async (slot: string) => {
    if (compact) return;
    setStatusNote(null);
    try {
      const res = await api<{ ok: boolean; keys: VaultKeyEntry[] }>(
        `/api/vault/keys/${encodeURIComponent(slot)}`,
        { method: "DELETE" },
      );
      setKeys(res.keys || []);
      setStatusNote({ kind: "ok", text: `Revoked ${slot} from zenko_vault.` });
      onVaultChanged?.();
    } catch (e: any) {
      setStatusNote({ kind: "err", text: e?.message || "Failed to remove key" });
    }
  };

  const handleVerify = async (entry: VaultKeyEntry) => {
    if (compact || !entry.provider_id) return;
    setVerifyingSlot(entry.slot);
    setStatusNote(null);
    try {
      const res = await api<{ ok: boolean; detail?: string; error?: string }>(
        "/api/setup/verify-provider",
        {
          method: "POST",
          body: JSON.stringify({ provider_kind: entry.provider_id }),
        },
      );
      setStatusNote({
        kind: res.ok ? "ok" : "err",
        text: res.ok
          ? `${entry.label} verified (${res.detail || "connected"}).`
          : res.error || `${entry.label} verification failed.`,
      });
    } catch (e: any) {
      setStatusNote({ kind: "err", text: e?.message || `Verification failed for ${entry.label}` });
    } finally {
      setVerifyingSlot(null);
    }
  };

  return (
    <div className={cn("z-surface-card flex flex-col gap-3", compact && "!p-3", className)}>
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <KeyRound size={compact ? 14 : 15} style={{ color: "var(--accent)" }} />
          <div>
            <h2 className={cn("font-semibold text-[var(--fg)]", compact ? "text-[12.5px]" : "text-[14px]")}>
              API Keys Vault
            </h2>
            {!compact ? (
              <p className="font-mono text-[11px] text-[var(--muted)]">
                ChaCha20-Poly1305 encrypted at rest · {configuredCount}/{previewKeys.length} slots configured
              </p>
            ) : null}
          </div>
        </div>
        {!compact ? (
          <div className="flex items-center gap-1.5">
            <button
              type="button"
              onClick={() => {
                setAddingCustom((v) => !v);
                setEditingSlot(null);
                setSecretInput("");
              }}
              className="z-btn z-btn-secondary z-btn-sm font-mono text-[11px]"
            >
              <Plus size={12} /> Add Key
            </button>
            <button
              type="button"
              onClick={loadKeys}
              aria-label="Refresh API keys"
              className="z-btn z-btn-ghost z-btn-sm !px-2"
            >
              <RefreshCw size={12} className={loading ? "animate-spin" : ""} />
            </button>
          </div>
        ) : (
          <span className="font-mono text-[10px] text-[var(--muted)]">
            {configuredCount}/{previewKeys.length} active
          </span>
        )}
      </div>

      {statusNote ? (
        <div
          className={cn(
            "flex items-center justify-between rounded-[var(--radius-sm)] border px-2.5 py-1.5 font-mono text-[11px]",
            statusNote.kind === "ok"
              ? "border-[var(--accent)]/40 bg-[var(--bg)] text-[var(--fg)]"
              : "border-[var(--destructive)]/45 bg-[var(--bg)] text-[var(--destructive)]",
          )}
        >
          <span className="truncate">{statusNote.text}</span>
          <button
            type="button"
            onClick={() => setStatusNote(null)}
            className="ml-2 cursor-pointer text-[var(--muted)] hover:text-[var(--fg)]"
          >
            <X size={12} />
          </button>
        </div>
      ) : null}

      <AnimatePresence initial={false}>
        {addingCustom && !compact ? (
          <motion.div
            initial={reduced ? { opacity: 1 } : { opacity: 0, height: 0 }}
            animate={{ opacity: 1, height: "auto" }}
            exit={reduced ? { opacity: 0 } : { opacity: 0, height: 0 }}
            className="overflow-hidden"
          >
            <div className="flex flex-col gap-2 rounded-[var(--radius-sm)] border border-[var(--accent)]/35 bg-[var(--bg)]/85 p-2.5 sm:flex-row sm:items-center">
              <input
                value={customSlot}
                onChange={(e) => setCustomSlot(e.target.value)}
                placeholder="slot_name (e.g. mcp_github_token)"
                className="h-8 flex-1 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-2.5 font-mono text-[11.5px] text-[var(--fg)] placeholder:text-[var(--muted)]/60 focus:border-[var(--accent)] focus:outline-none"
              />
              <div className="relative flex flex-1 items-center">
                <input
                  type={revealInput ? "text" : "password"}
                  value={secretInput}
                  onChange={(e) => setSecretInput(e.target.value)}
                  placeholder="Paste API key or token..."
                  className="h-8 w-full rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] pl-2.5 pr-8 font-mono text-[11.5px] text-[var(--fg)] placeholder:text-[var(--muted)]/60 focus:border-[var(--accent)] focus:outline-none"
                />
                <button
                  type="button"
                  onClick={() => setRevealInput((v) => !v)}
                  className="absolute right-2 cursor-pointer text-[var(--muted)] hover:text-[var(--fg)]"
                >
                  {revealInput ? <EyeOff size={12.5} /> : <Eye size={12.5} />}
                </button>
              </div>
              <button
                type="button"
                disabled={saving || !customSlot.trim() || !secretInput.trim()}
                onClick={() => handleSave(customSlot)}
                className="z-btn z-btn-primary z-btn-sm shrink-0 font-mono text-[11px]"
              >
                {saving ? "Saving..." : "Encrypt & Save"}
              </button>
            </div>
          </motion.div>
        ) : null}
      </AnimatePresence>

      <div className="flex flex-col divide-y divide-[var(--border)]/65 rounded-[var(--radius-sm)] border border-[var(--border)]/80 bg-[var(--bg)]/60">
        {previewKeys.map((entry) => {
          const isEditing = editingSlot === entry.slot;
          const isCopied = copiedSlot === entry.slot;
          return (
            <div key={entry.slot} className="flex flex-col gap-2 px-3 py-2.5">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex min-w-0 items-center gap-2.5">
                  <span
                    className={cn(
                      "grid size-7 shrink-0 place-items-center rounded-[var(--radius-sm)] border",
                      entry.configured
                        ? "border-[var(--accent)]/35 bg-[var(--surface)] text-[var(--accent)]"
                        : "border-[var(--border)] bg-[var(--surface)] text-[var(--muted)]",
                    )}
                  >
                    {entry.configured ? <ShieldCheck size={13.5} /> : <KeyRound size={13} />}
                  </span>
                  <div className="min-w-0">
                    <div className="flex flex-wrap items-center gap-1.5">
                      <span className="truncate text-[12.5px] font-medium text-[var(--fg)]">
                        {entry.label}
                      </span>
                      <span className="rounded border border-[var(--border)] bg-[var(--surface)] px-1.5 py-px font-mono text-[9.5px] uppercase text-[var(--muted)]">
                        {CATEGORY_LABEL[entry.category]}
                      </span>
                      {entry.active ? (
                        <span
                          className="rounded px-1.5 py-px font-mono text-[9.5px] font-medium"
                          style={{
                            color: "var(--accent)",
                            backgroundColor: "color-mix(in srgb, var(--accent) 12%, transparent)",
                          }}
                        >
                          Active
                        </span>
                      ) : null}
                    </div>
                    <div className="mt-0.5 flex flex-wrap items-center gap-2 font-mono text-[10.5px] text-[var(--muted)]">
                      <span className="truncate">{entry.slot}</span>
                      {entry.masked_preview ? (
                        <span className="rounded bg-[var(--surface)] px-1.5 py-px text-[var(--fg)]/85">
                          {entry.masked_preview}
                        </span>
                      ) : (
                        <span className="opacity-65">Not configured</span>
                      )}
                    </div>
                  </div>
                </div>

                {!compact ? (
                  <div className="flex shrink-0 items-center gap-1">
                    <button
                      type="button"
                      title="Copy slot name"
                      onClick={() => {
                        navigator.clipboard?.writeText(entry.slot).catch(() => {});
                        setCopiedSlot(entry.slot);
                        window.setTimeout(() => setCopiedSlot(null), 1400);
                      }}
                      className="inline-flex h-7 cursor-pointer items-center gap-1 rounded-[var(--radius-sm)] border border-transparent px-2 font-mono text-[10.5px] text-[var(--muted)] transition-colors hover:border-[var(--border)] hover:bg-[var(--surface)] hover:text-[var(--fg)]"
                    >
                      {isCopied ? (
                        <Check size={11.5} style={{ color: "var(--accent)" }} />
                      ) : (
                        <Copy size={11.5} />
                      )}
                    </button>
                    {entry.configured && entry.category === "provider" && entry.provider_id ? (
                      <button
                        type="button"
                        disabled={verifyingSlot === entry.slot}
                        onClick={() => handleVerify(entry)}
                        className="inline-flex h-7 cursor-pointer items-center gap-1 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-2 font-mono text-[10.5px] text-[var(--muted)] transition-colors hover:border-[var(--accent)]/45 hover:text-[var(--fg)]"
                      >
                        <RefreshCw
                          size={10.5}
                          className={verifyingSlot === entry.slot ? "animate-spin" : ""}
                        />
                        <span>Test</span>
                      </button>
                    ) : null}
                    <button
                      type="button"
                      onClick={() => {
                        setAddingCustom(false);
                        setEditingSlot(isEditing ? null : entry.slot);
                        setSecretInput("");
                        setRevealInput(false);
                      }}
                      className="inline-flex h-7 cursor-pointer items-center rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-2.5 font-mono text-[10.5px] text-[var(--fg)]/90 transition-colors hover:border-[var(--accent)]/50 hover:text-[var(--accent)]"
                    >
                      {isEditing ? "Cancel" : entry.configured ? "Rotate" : "Add"}
                    </button>
                    {entry.configured ? (
                      <button
                        type="button"
                        aria-label={`Revoke ${entry.label} key`}
                        onClick={() => handleDelete(entry.slot)}
                        className="inline-flex h-7 w-7 cursor-pointer items-center justify-center rounded-[var(--radius-sm)] border border-transparent text-[var(--muted)] transition-colors hover:border-[var(--destructive)]/40 hover:text-[var(--destructive)]"
                      >
                        <Trash2 size={12} />
                      </button>
                    ) : null}
                  </div>
                ) : null}
              </div>

              <AnimatePresence initial={false}>
                {isEditing && !compact ? (
                  <motion.div
                    initial={reduced ? { opacity: 1 } : { opacity: 0, height: 0 }}
                    animate={{ opacity: 1, height: "auto" }}
                    exit={reduced ? { opacity: 0 } : { opacity: 0, height: 0 }}
                    className="overflow-hidden"
                  >
                    <div className="flex items-center gap-2 pt-1">
                      <div className="relative flex flex-1 items-center">
                        <input
                          type={revealInput ? "text" : "password"}
                          value={secretInput}
                          onChange={(e) => setSecretInput(e.target.value)}
                          placeholder={`Enter ${entry.label} secret key...`}
                          className="h-8 w-full rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] pl-2.5 pr-8 font-mono text-[11.5px] text-[var(--fg)] placeholder:text-[var(--muted)]/60 focus:border-[var(--accent)] focus:outline-none"
                        />
                        <button
                          type="button"
                          onClick={() => setRevealInput((v) => !v)}
                          className="absolute right-2 cursor-pointer text-[var(--muted)] hover:text-[var(--fg)]"
                        >
                          {revealInput ? <EyeOff size={12.5} /> : <Eye size={12.5} />}
                        </button>
                      </div>
                      <button
                        type="button"
                        disabled={saving || !secretInput.trim()}
                        onClick={() => handleSave(entry.slot)}
                        className="z-btn z-btn-primary z-btn-sm shrink-0 font-mono text-[11px]"
                      >
                        {saving ? "Saving..." : "Save"}
                      </button>
                    </div>
                  </motion.div>
                ) : null}
              </AnimatePresence>
            </div>
          );
        })}
      </div>
    </div>
  );
}
