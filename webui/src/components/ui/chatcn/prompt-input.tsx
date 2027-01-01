"use client"

import * as React from "react"
import { Button, type ButtonProps } from "@/components/ui/chatcn/button"
import { DropZoneOverlay } from "@/components/ui/chatcn/drop-zone"
import { SendButton, type SendButtonProps } from "@/components/ui/chatcn/send-button"
import { Tooltip } from "@/components/ui/chatcn/tooltip"
import { useChatcnAutoResize } from "@/hooks/use-chatcn-auto-resize"
import { type FileRejection, sortFiles, useChatcnFileDrop } from "@/hooks/use-chatcn-file-drop"
import { type SubmitOn, useChatcnImeSubmit } from "@/hooks/use-chatcn-ime-submit"
import { PaperclipIcon } from "@/lib/chatcn-icons"
import {
  SmoothCaretTextarea,
  type ComposerAutocompleteHint,
  type ComposerAutocompleteStyle,
  type ComposerCursorSpeed,
  type ComposerCursorStyle,
  type ComposerInputAnimation,
} from "@/components/chat/SmoothCaretTextarea"
import { cn } from "@/lib/utils"

/* -------------------------------------------------------------------------------------------------
 * Types and context
 * -----------------------------------------------------------------------------------------------*/

type PromptInputStatus = "idle" | "submitting" | "streaming"
type PromptInputVariant = "default" | "floating" | "minimal" | "hero"
type FileSource = "paste" | "drop" | "picker"

interface PromptInputContextValue {
  value: string
  setValue: (value: string) => void
  submit: () => void
  stop: () => void
  status: PromptInputStatus
  disabled: boolean
  /** Nothing to send: no text and no `hasContent`. */
  empty: boolean
  variant: PromptInputVariant
  submitOn: SubmitOn
  textareaRef: React.RefObject<HTMLTextAreaElement | null>
  openFilePicker: () => void
  /** False when no `onFiles` handler is set. */
  acceptsFiles: boolean
  handlePaste: (event: React.ClipboardEvent<HTMLTextAreaElement>) => void
  shouldSuppressLeakedPasteChange: (nextValue: string) => boolean
  isPasteLeakGuardActive: () => boolean
  clearPasteLeakGuard: () => void
}

const PromptInputContext = React.createContext<PromptInputContextValue | null>(null)

/** Reads the composer state from inside a `PromptInput`, for custom tools and actions. */
function usePromptInput() {
  const context = React.useContext(PromptInputContext)
  if (!context) throw new Error("usePromptInput must be used inside <PromptInput>.")
  return context
}

/* -------------------------------------------------------------------------------------------------
 * PromptInput
 * -----------------------------------------------------------------------------------------------*/

interface PromptInputProps
  extends Omit<React.ComponentProps<"form">, "onSubmit" | "onChange" | "defaultValue"> {
  value?: string
  defaultValue?: string
  onValueChange?: (value: string) => void
  /** Enter, Cmd/Ctrl+Enter or the send button. Not called while empty, disabled or busy. */
  onSubmit?: (message: { text: string }) => void
  /** `streaming` turns Send into Stop and makes Escape call `onStop`. */
  status?: PromptInputStatus
  onStop?: () => void
  disabled?: boolean
  /**
   * - `default`: card with a toolbar row under the text.
   * - `floating`: translucent with a background blur, for composers over content.
   * - `minimal`: one row, text and actions inline.
   * - `hero`: larger type and padding for empty states.
   */
  variant?: PromptInputVariant
  /** Files from paste, drop or the attach button, already filtered by `accept` and limits. */
  onFiles?: (files: File[], source: FileSource) => void
  /** Native desktop clipboard fallback when WebKitGTK omits copied file/image blobs from `clipboardData.files`. */
  onClipboardFallback?: (hints: {
    uriList: string[]
    pathHints: string[]
    plainText: string
    allowTextFallback?: boolean
  }) => void | Promise<void>
  /** Files refused by `accept`, `maxFileSize` or `maxFiles`, with the reason. */
  onFilesRejected?: (rejections: FileRejection[]) => void
  /** Same syntax as `<input accept>`. */
  accept?: string
  maxFileSize?: number
  maxFiles?: number
  /** Pasted text this long or longer becomes a `Pasted text.txt` file. Off by default. */
  pasteTextAsFileAt?: number
  /** Allow sending with empty text, for example when files are attached. */
  hasContent?: boolean
  submitOn?: SubmitOn
  /** Clear the text after sending in uncontrolled mode. Default true. */
  clearOnSubmit?: boolean
  /** Drop overlay copy. */
  dropLabel?: React.ReactNode
  dropHint?: React.ReactNode
  /** Omit default ChatCN surface classes when a custom kit variant supplies its own full shell styling. */
  suppressDefaultSurface?: boolean
  /** Omit default ChatCN static focusRing when caller supplies customizable focus animations. */
  suppressDefaultFocusRing?: boolean
}

const surface: Record<PromptInputVariant, string> = {
  default: "rounded-chatcn-xl bg-chatcn-card shadow-chatcn-sm",
  // Floating chrome is the one place translucency is allowed. Solid where blur is unsupported.
  floating: cn(
    "rounded-chatcn-xl shadow-chatcn-lg bg-chatcn-card",
    "supports-[backdrop-filter:blur(0)]:bg-[color-mix(in_oklch,var(--chatcn-card)_80%,transparent)] supports-[backdrop-filter:blur(0)]:backdrop-blur-lg",
  ),
  minimal: "rounded-chatcn-2xl bg-chatcn-card shadow-chatcn-sm flex-row items-end gap-1 p-1.5",
  hero: "rounded-chatcn-2xl bg-chatcn-card shadow-chatcn-sm",
}

/** The input-focus ring from the spec: 1 px ink edge plus a 3 px soft halo. Never animated. */
const focusRing =
  "focus-within:shadow-[0_0_0_1px_var(--chatcn-gray-900),0_0_0_4px_var(--chatcn-alpha-300)]"

/**
 * The composer. A form with a growing textarea, slots for attachments and tools, and the send
 * button. Enter sends, Shift+Enter adds a line, Cmd/Ctrl+Enter also sends, IME composition never
 * sends, Escape stops a streaming response. Images pasted or dropped become files, never a lost
 * paste.
 */
function stripSurroundingQuotes(raw: string): string {
  const t = raw.trim()
  if (
    t.length >= 2 &&
    ((t.startsWith("'") && t.endsWith("'")) || (t.startsWith('"') && t.endsWith('"')))
  ) {
    return t.slice(1, -1).trim()
  }
  return t
}

function splitNonEmptyLines(raw: string): string[] {
  return raw
    .split("\r")
    .join("")
    .split("\n")
    .map((l) => l.trim())
    .filter((l) => l.length > 0 && !l.startsWith("#"))
}

function isWindowsDrivePath(line: string): boolean {
  if (line.length < 4) return false
  const c = line.charCodeAt(0)
  const isLetter = (c >= 65 && c <= 90) || (c >= 97 && c <= 122)
  return isLetter && line[1] === ":" && (line[2] === "\\" || line[2] === "/")
}

function isLocalPathLine(raw: string): boolean {
  const line = stripSurroundingQuotes(raw)
  if (line.length < 2 || line.includes("\t")) return false
  if (line.startsWith("/") && !line.startsWith("//")) return true
  if (line.startsWith("~/") && line.length >= 3) return true
  if (isWindowsDrivePath(line)) return true
  return false
}

function isFileUriLine(raw: string): boolean {
  const line = stripSurroundingQuotes(raw)
  return line.startsWith("file:///") || line.startsWith("file://localhost/")
}

function extractBasenameFromPathOrUri(raw: string): string {
  const clean = stripSurroundingQuotes(raw)
  let decoded = clean
  if (isFileUriLine(clean)) {
    try {
      decoded = decodeURIComponent(clean)
    } catch {
      decoded = clean
    }
  }
  const normalized = decoded.split("\\").join("/")
  const trimmed = normalized.endsWith("/") ? normalized.slice(0, -1) : normalized
  const slash = trimmed.lastIndexOf("/")
  return slash >= 0 ? trimmed.slice(slash + 1) : trimmed
}

/**
 * Removes leaked local file-path or `file://` URI lines from composer text when the exact same
 * filename(s) were just attached via Ctrl+V paste (e.g. WebKitGTK / Linux file managers that emit
 * both a file payload and a plain-text path). Preserves all user-authored prose untouched.
 */
export function stripLeakedPastedAttachmentPaths(
  currentValue: string,
  attachedNames: readonly string[],
): string {
  if (!currentValue || attachedNames.length === 0) return currentValue
  const nameSet = new Set(
    attachedNames
      .map((n) => n.trim().toLowerCase())
      .filter((n) => n.length > 0),
  )
  if (nameSet.size === 0) return currentValue

  const matchesAttachedPath = (candidate: string): boolean => {
    const t = candidate.trim()
    if (!t) return false
    if (!isLocalPathLine(t) && !isFileUriLine(t)) return false
    const base = extractBasenameFromPathOrUri(t).toLowerCase()
    return base.length > 0 && nameSet.has(base)
  }

  const rawLines = currentValue.split("\r").join("").split("\n")
  let changed = false
  const keptLines: string[] = []
  for (const line of rawLines) {
    if (matchesAttachedPath(line)) {
      changed = true
      continue
    }
    let updatedLine = line
    for (const marker of ["file:///", "file://localhost/", "/home/", "/tmp/", "/Users/", "~/"]) {
      const idx = updatedLine.lastIndexOf(marker)
      if (idx > 0) {
        const tail = updatedLine.slice(idx)
        if (matchesAttachedPath(tail)) {
          updatedLine = updatedLine.slice(0, idx).trimEnd()
          changed = true
          break
        }
      }
    }
    keptLines.push(updatedLine)
  }
  if (!changed) return currentValue
  return keptLines.join("\n").trim()
}

/**
 * Extracts copied desktop file `file://` URIs and local POSIX path lines emitted by Linux/macOS
 * file managers (`text/uri-list`, `x-special/gnome-copied-files`, or `text/plain`) without regex.
 */
export function extractClipboardFileHints(
  uriListRaw: string,
  plainText: string,
): { uriHints: string[]; pathHints: string[] } {
  const uriHints: string[] = []
  const pathHints: string[] = []
  const seen = new Set<string>()
  const pushUri = (raw: string) => {
    const clean = stripSurroundingQuotes(raw)
    if (!isFileUriLine(clean) || seen.has(clean)) return
    seen.add(clean)
    uriHints.push(clean)
  }
  const pushPath = (raw: string) => {
    const clean = stripSurroundingQuotes(raw)
    if (!isLocalPathLine(clean) || seen.has(clean)) return
    seen.add(clean)
    pathHints.push(clean)
  }

  for (const line of splitNonEmptyLines(uriListRaw)) {
    if (line === "copy" || line === "cut") continue
    if (isFileUriLine(line)) pushUri(line)
    else if (isLocalPathLine(line)) pushPath(line)
  }

  const trimmedPlain = plainText.trim()
  if (trimmedPlain.length > 0 && trimmedPlain.length <= 4096) {
    const lines = splitNonEmptyLines(trimmedPlain).filter((l) => l !== "copy" && l !== "cut")
    if (lines.length > 0 && lines.length <= 16) {
      if (lines.every((l) => isFileUriLine(l))) {
        for (const l of lines) pushUri(l)
      } else if (lines.every((l) => isLocalPathLine(l))) {
        for (const l of lines) pushPath(l)
      }
    }
  }

  return { uriHints, pathHints }
}

async function readAsyncClipboardImageFiles(): Promise<File[]> {
  if (typeof navigator === "undefined" || typeof navigator.clipboard?.read !== "function") {
    return []
  }
  try {
    const items = await navigator.clipboard.read()
    const files: File[] = []
    let seq = 1
    for (const item of items) {
      const imageType = item.types.find((t) => t.startsWith("image/"))
      if (!imageType) continue
      const blob = await item.getType(imageType)
      if (blob.size > 0) {
        const ext = imageType.split("/")[1]?.split(";")[0] || "png"
        files.push(new File([blob], `pasted-image-${seq}.${ext}`, { type: imageType }))
        seq += 1
      }
    }
    return files
  } catch {
    return []
  }
}

function PromptInput({
  value: valueProp,
  defaultValue = "",
  onValueChange,
  onSubmit,
  status = "idle",
  onStop,
  disabled = false,
  variant = "default",
  onFiles,
  onClipboardFallback,
  onFilesRejected,
  accept,
  maxFileSize,
  maxFiles,
  pasteTextAsFileAt,
  hasContent = false,
  submitOn = "auto",
  clearOnSubmit = true,
  dropLabel,
  dropHint,
  suppressDefaultSurface = false,
  suppressDefaultFocusRing = false,
  className,
  children,
  onKeyDown,
  onPointerDown,
  ...props
}: PromptInputProps) {
  const [valueState, setValueState] = React.useState(defaultValue)
  const controlled = valueProp !== undefined
  const value = controlled ? valueProp : valueState
  const textareaRef = React.useRef<HTMLTextAreaElement>(null)
  const fileInputRef = React.useRef<HTMLInputElement>(null)
  // Defense-in-depth guard: if WebKitGTK's native paste signal leaks a copied file path into the
  // `<textarea>` despite `event.preventDefault()`, revert the leaked path within the same paste window.
  const pasteLeakGuardRef = React.useRef<{
    beforeValue: string
    selStart: number
    selEnd: number
    expiresAt: number
  } | null>(null)

  const PASTE_LEAK_GUARD_WINDOW_MS = 900

  const isPasteLeakGuardActive = React.useCallback((): boolean => {
    const guard = pasteLeakGuardRef.current
    if (!guard) return false
    if (performance.now() > guard.expiresAt) {
      pasteLeakGuardRef.current = null
      return false
    }
    return true
  }, [])

  const revertTextareaToGuard = React.useCallback(
    (guard: { beforeValue: string; selStart: number; selEnd: number }) => {
      const ta = textareaRef.current
      if (ta && ta.value !== guard.beforeValue) {
        ta.value = guard.beforeValue
        requestAnimationFrame(() => {
          try {
            ta.setSelectionRange(guard.selStart, guard.selEnd)
          } catch {
            // ignore
          }
        })
      }
      if (value !== guard.beforeValue) {
        if (!controlled) setValueState(guard.beforeValue)
        onValueChange?.(guard.beforeValue)
      }
    },
    [controlled, onValueChange, value],
  )

  const armPasteLeakGuard = React.useCallback(() => {
    const ta = textareaRef.current
    const snap = {
      beforeValue: ta ? ta.value : value,
      selStart: ta?.selectionStart ?? value.length,
      selEnd: ta?.selectionEnd ?? value.length,
      expiresAt: performance.now() + PASTE_LEAK_GUARD_WINDOW_MS,
    }
    pasteLeakGuardRef.current = snap
    // Post-paste microtask + animation-frame reconciliation catches WebKitGTK native GTK3
    // paste insertions that bypass `preventDefault()` on synthetic React events.
    const reconcile = () => {
      const active = pasteLeakGuardRef.current
      if (!active || active !== snap) return
      const el = textareaRef.current
      if (!el || el.value === snap.beforeValue) return
      const prefix = snap.beforeValue.slice(0, snap.selStart)
      const suffix = snap.beforeValue.slice(snap.selEnd)
      const inserted =
        el.value.startsWith(prefix) && el.value.endsWith(suffix)
          ? el.value.slice(prefix.length, el.value.length - suffix.length)
          : el.value
      const { uriHints, pathHints } = extractClipboardFileHints("", inserted)
      if (uriHints.length > 0 || pathHints.length > 0) {
        pasteLeakGuardRef.current = null
        revertTextareaToGuard(snap)
      }
    }
    queueMicrotask(reconcile)
    requestAnimationFrame(reconcile)
  }, [revertTextareaToGuard, value])

  const clearPasteLeakGuard = React.useCallback(() => {
    pasteLeakGuardRef.current = null
  }, [])

  const shouldSuppressLeakedPasteChange = React.useCallback((nextValue: string): boolean => {
    const guard = pasteLeakGuardRef.current
    if (!guard) return false
    if (performance.now() > guard.expiresAt) {
      pasteLeakGuardRef.current = null
      return false
    }
    if (nextValue === guard.beforeValue) return false
    // Extract the inserted delta around the saved caret range and suppress it if it looks like a
    // file path / URI leaked by a WebView ignoring `preventDefault()` on an attachment paste.
    const prefix = guard.beforeValue.slice(0, guard.selStart)
    const suffix = guard.beforeValue.slice(guard.selEnd)
    const inserted =
      nextValue.startsWith(prefix) && nextValue.endsWith(suffix)
        ? nextValue.slice(prefix.length, nextValue.length - suffix.length)
        : nextValue
    const { uriHints, pathHints } = extractClipboardFileHints("", inserted)
    if (uriHints.length > 0 || pathHints.length > 0) {
      pasteLeakGuardRef.current = null
      revertTextareaToGuard(guard)
      return true
    }
    return false
  }, [revertTextareaToGuard])

  const setValue = React.useCallback(
    (next: string) => {
      if (!controlled) setValueState(next)
      onValueChange?.(next)
    },
    [controlled, onValueChange],
  )

  const empty = value.trim().length === 0 && !hasContent

  const submit = () => {
    if (disabled || status !== "idle" || empty) return
    onSubmit?.({ text: value })
    if (!controlled && clearOnSubmit) setValueState("")
  }

  const stop = () => {
    if (status === "streaming") onStop?.()
  }

  const limits = { accept, maxSize: maxFileSize, maxFiles }
  const deliver = (files: File[], source: FileSource) => {
    const { accepted, rejected } = sortFiles(files, limits)
    if (accepted.length) onFiles?.(accepted, source)
    if (rejected.length) onFilesRejected?.(rejected)
  }

  const drop = useChatcnFileDrop({
    ...limits,
    disabled: disabled || !onFiles,
    onFiles: (files) => onFiles?.(files, "drop"),
    onReject: onFilesRejected,
  })

  const handlePaste = (event: React.ClipboardEvent<HTMLElement>) => {
    if (!onFiles && !onClipboardFallback) return
    const data = event.clipboardData
    if (!data) return
    const seen = new Set<string>()
    const collected: File[] = []
    const pushUnique = (f: File | null) => {
      if (!f) return
      const key = `${f.name}:${f.size}:${f.type}:${f.lastModified}`
      if (seen.has(key)) return
      seen.add(key)
      collected.push(f)
    }
    for (const f of Array.from(data.files ?? [])) pushUnique(f)
    for (const item of Array.from(data.items ?? [])) {
      if (item.kind === "file") pushUnique(item.getAsFile())
    }
    const text = data.getData("text/plain")
    const uriListRaw =
      data.getData("text/uri-list") || data.getData("x-special/gnome-copied-files") || ""
    const { uriHints, pathHints } = extractClipboardFileHints(uriListRaw, text)

    // 1. Direct browser File / Image paste (screenshots, copied files in Chromium/Firefox).
    if (collected.length > 0) {
      armPasteLeakGuard()
      event.preventDefault()
      event.stopPropagation()
      deliver(collected, "paste")
      return
    }

    // 2. Copied desktop files exposing `file://` URIs or Linux file-manager path lines (Nautilus / Dolphin / Thunar).
    if ((uriHints.length > 0 || pathHints.length > 0) && onClipboardFallback) {
      armPasteLeakGuard()
      event.preventDefault()
      event.stopPropagation()
      void onClipboardFallback({
        uriList: uriHints,
        pathHints,
        plainText: uriHints.length > 0 ? "" : text,
        allowTextFallback: false,
      })
      return
    }

    // 3. Empty text payload on paste (e.g. WebKitGTK screenshot or copied file where `clipboardData`
    //    omits `files` AND hides `text/plain` while native GTK still attempts to paste a file path).
    if (text.length === 0) {
      if (onClipboardFallback) {
        armPasteLeakGuard()
        event.preventDefault()
        event.stopPropagation()
      }
      void (async () => {
        const asyncImages = await readAsyncClipboardImageFiles()
        if (asyncImages.length > 0) {
          deliver(asyncImages, "paste")
        } else if (onClipboardFallback) {
          await onClipboardFallback({
            uriList: [],
            pathHints: [],
            plainText: "",
            allowTextFallback: true,
          })
        }
      })()
      return
    }

    if (pasteTextAsFileAt !== undefined && text.length >= pasteTextAsFileAt) {
      event.preventDefault()
      deliver([new File([text], "Pasted text.txt", { type: "text/plain" })], "paste")
    }
  }

  const context: PromptInputContextValue = {
    value,
    setValue,
    submit,
    stop,
    status,
    disabled,
    empty,
    variant,
    submitOn,
    textareaRef,
    openFilePicker: () => fileInputRef.current?.click(),
    acceptsFiles: Boolean(onFiles),
    handlePaste,
    shouldSuppressLeakedPasteChange,
    isPasteLeakGuardActive,
    clearPasteLeakGuard,
  }

  // Announce the switch to Stop once, not every token.
  const [announcement, setAnnouncement] = React.useState("")
  const prevStatus = React.useRef(status)
  React.useEffect(() => {
    if (prevStatus.current === status) return
    if (status === "streaming") setAnnouncement("Generating. Press Escape to stop.")
    else if (prevStatus.current === "streaming") setAnnouncement("")
    prevStatus.current = status
  }, [status])

  return (
    <PromptInputContext.Provider value={context}>
      <form
        data-slot="prompt-input"
        data-variant={variant}
        data-prompt-state={status}
        data-disabled={disabled ? "" : undefined}
        aria-disabled={disabled || undefined}
        className={cn(
          "group/prompt-input @container/prompt-input relative flex w-full min-w-0 cursor-text flex-col",
          "forced-colors:border forced-colors:border-[CanvasText]",
          !suppressDefaultSurface && surface[variant],
          !disabled && !suppressDefaultFocusRing && focusRing,
          disabled && "bg-chatcn-bg-subtle shadow-chatcn-border cursor-not-allowed",
          className,
        )}
        onSubmit={(event) => {
          event.preventDefault()
          if (status === "streaming") return
          submit()
        }}
        onPaste={(event) => {
          if (event.defaultPrevented || event.target === textareaRef.current) return
          handlePaste(event)
        }}
        onKeyDown={(event) => {
          onKeyDown?.(event)
          // Escape from anywhere in the composer (not from portalled menus) stops the response.
          if (
            event.key === "Escape" &&
            !event.defaultPrevented &&
            status === "streaming" &&
            event.currentTarget.contains(event.target as Node)
          ) {
            event.preventDefault()
            stop()
          }
        }}
        onPointerDown={(event) => {
          onPointerDown?.(event)
          // A click on the surface (not a control or editable text) puts the caret in the textarea.
          const target = event.target as HTMLElement
          if (
            event.button === 0 &&
            !disabled &&
            !target.closest(
              "button,a,input,textarea,select,[role=button],[data-slot=attachment],[contenteditable=true]",
            )
          ) {
            event.preventDefault()
            textareaRef.current?.focus()
          }
        }}
        {...drop.rootProps}
        {...props}
      >
        {children}
        {onFiles ? (
          <>
            <input
              ref={fileInputRef}
              type="file"
              multiple={maxFiles !== 1}
              accept={accept}
              tabIndex={-1}
              aria-hidden="true"
              className="hidden"
              onChange={(event) => {
                deliver(Array.from(event.target.files ?? []), "picker")
                event.target.value = ""
              }}
            />
            <DropZoneOverlay state={drop.state} accept={accept} label={dropLabel} hint={dropHint} />
          </>
        ) : null}
        <span aria-live="polite" className="sr-only">
          {announcement}
        </span>
      </form>
    </PromptInputContext.Provider>
  )
}

/* -------------------------------------------------------------------------------------------------
 * Textarea
 * -----------------------------------------------------------------------------------------------*/

const textareaVariant: Record<PromptInputVariant, string> = {
  default: "chatcn-text-15 min-h-[60px] px-4 pt-4 pb-2.5 text-[14.5px] leading-relaxed",
  floating: "chatcn-text-15 min-h-[60px] px-4 pt-4 pb-2.5 text-[14.5px] leading-relaxed",
  minimal: "chatcn-text-15 min-h-10 flex-1 px-3 py-2",
  hero: "chatcn-text-18 min-h-28 px-5 pt-5 pb-2.5 tracking-[-0.005em]",
}

interface PromptInputTextareaProps
  extends Omit<React.ComponentProps<"textarea">, "value" | "defaultValue"> {
  cursorStyle?: ComposerCursorStyle
  cursorSpeed?: ComposerCursorSpeed
  inputAnimation?: ComposerInputAnimation
  cursorWrapperClassName?: string
  ghostText?: string
  ghostSource?: string
  ghostStyle?: ComposerAutocompleteStyle
  ghostOpacity?: number
  ghostHintBadge?: ComposerAutocompleteHint
  ghostBadgeChrome?: string
  ghostPreviewForce?: boolean
  onAcceptGhostFull?: () => void
  onAcceptGhostWord?: () => void
  onDismissGhost?: () => void
}

/**
 * Grows with its content up to 40% of the viewport, then scrolls. On touch screens the type is
 * at least 16 px so iOS never zooms in on focus.
 */
function PromptInputTextarea({
  className,
  placeholder = "Ask anything…",
  cursorStyle = "native",
  cursorSpeed = "smooth",
  inputAnimation = "none",
  cursorWrapperClassName,
  ghostText,
  ghostSource,
  ghostStyle,
  ghostOpacity,
  ghostHintBadge,
  ghostBadgeChrome,
  ghostPreviewForce,
  onAcceptGhostFull,
  onAcceptGhostWord,
  onDismissGhost,
  onChange,
  onKeyDown,
  onPaste,
  onScroll,
  onCompositionStart,
  onCompositionEnd,
  ref,
  ...props
}: PromptInputTextareaProps) {
  const {
    value,
    setValue,
    submit,
    stop,
    status,
    disabled,
    variant,
    submitOn,
    textareaRef,
    handlePaste,
    shouldSuppressLeakedPasteChange,
    isPasteLeakGuardActive,
    clearPasteLeakGuard,
  } = usePromptInput()

  // Native capture-phase `beforeinput` interception blocks WebKitGTK / Chromium from inserting
  // leaked local file paths or `file://` URIs into `<textarea>` during file/image Ctrl+V pastes.
  React.useEffect(() => {
    const el = textareaRef.current
    if (!el) return
    const onNativeBeforeInput = (event: InputEvent) => {
      if (event.inputType !== "insertFromPaste" && event.inputType !== "insertFromDrop") {
        return
      }
      const rawData =
        typeof event.data === "string" && event.data.length > 0
          ? event.data
          : event.dataTransfer?.getData("text/plain") || ""
      const uriRaw = event.dataTransfer?.getData("text/uri-list") || ""
      const { uriHints, pathHints } = extractClipboardFileHints(uriRaw, rawData)
      if (isPasteLeakGuardActive() || uriHints.length > 0 || pathHints.length > 0) {
        event.preventDefault()
        event.stopImmediatePropagation()
      }
    }
    el.addEventListener("beforeinput", onNativeBeforeInput, { capture: true })
    return () => {
      el.removeEventListener("beforeinput", onNativeBeforeInput, { capture: true })
    }
  }, [isPasteLeakGuardActive, textareaRef])
  useChatcnAutoResize(textareaRef, { value })
  const edges = useScrollEdges(textareaRef, value)
  const ime = useChatcnImeSubmit({
    onSubmit: () => {
      if (status === "idle") submit()
    },
    onStop: stop,
    streaming: status === "streaming",
    submitOn,
    disabled,
  })

  const setRefs = (node: HTMLTextAreaElement | null) => {
    textareaRef.current = node
    if (typeof ref === "function") ref(node)
    else if (ref) ref.current = node
  }

  return (
    <SmoothCaretTextarea
      ref={setRefs}
      data-slot="prompt-input-textarea"
      name="message"
      rows={1}
      aria-label={props["aria-label"] ?? "Message"}
      autoComplete="off"
      placeholder={placeholder}
      disabled={disabled}
      value={value}
      cursorStyle={cursorStyle}
      cursorSpeed={cursorSpeed}
      inputAnimation={inputAnimation}
      wrapperClassName={cn(variant === "minimal" && "flex-1", cursorWrapperClassName)}
      ghostText={ghostText}
      ghostSource={ghostSource}
      ghostStyle={ghostStyle}
      ghostOpacity={ghostOpacity}
      ghostHintBadge={ghostHintBadge}
      ghostBadgeChrome={ghostBadgeChrome}
      ghostPreviewForce={ghostPreviewForce}
      onAcceptGhostFull={onAcceptGhostFull}
      onAcceptGhostWord={onAcceptGhostWord}
      onDismissGhost={onDismissGhost}
      onChange={(event) => {
        if (shouldSuppressLeakedPasteChange(event.target.value)) return
        onChange?.(event)
        setValue(event.target.value)
      }}
      onKeyDown={(event) => {
        if (!event.ctrlKey && !event.metaKey && event.key.length === 1) {
          clearPasteLeakGuard()
        }
        onKeyDown?.(event)
        ime.onKeyDown(event)
      }}
      onPaste={(event) => {
        onPaste?.(event)
        if (!event.defaultPrevented) handlePaste(event)
      }}
      onScroll={(event) => {
        onScroll?.(event)
        edges.update()
      }}
      data-fade-top={edges.top ? "" : undefined}
      data-fade-bottom={edges.bottom ? "" : undefined}
      onCompositionStart={(event) => {
        onCompositionStart?.(event)
        ime.onCompositionStart()
      }}
      onCompositionEnd={(event) => {
        onCompositionEnd?.(event)
        ime.onCompositionEnd()
      }}
      className={cn(
        "text-chatcn-fg placeholder:text-chatcn-fg-subtle block w-full resize-none bg-transparent outline-none",
        "chatcn-scroll field-sizing-content max-h-[40vh] overflow-y-auto [overflow-wrap:anywhere]",
        // Past the 40vh cap, the line cut by an edge fades out instead of ending mid-glyph.
        "data-[fade-bottom]:[--chatcn-fade-bottom:20px] data-[fade-top]:[--chatcn-fade-top:20px]",
        "[mask-image:linear-gradient(to_bottom,transparent,#000_var(--chatcn-fade-top,0px),#000_calc(100%-var(--chatcn-fade-bottom,0px)),transparent)]",
        "pointer-coarse:chatcn-text-16 disabled:cursor-not-allowed disabled:opacity-60",
        textareaVariant[variant],
        className,
      )}
      {...props}
    />
  )
}

/**
 * Which edges of a scrolled textarea hide text. Read on scroll, on value changes and on resize;
 * the attributes only change when an edge flips, so typing never re-renders for it.
 */
function useScrollEdges(ref: React.RefObject<HTMLTextAreaElement | null>, value: string) {
  const [edges, setEdges] = React.useState({ top: false, bottom: false })
  const update = React.useCallback(() => {
    const el = ref.current
    if (!el) return
    const top = el.scrollTop > 1
    const bottom = el.scrollHeight - el.clientHeight - el.scrollTop > 1
    setEdges((prev) => (prev.top === top && prev.bottom === bottom ? prev : { top, bottom }))
  }, [ref])
  React.useLayoutEffect(update, [update, value])
  React.useEffect(() => {
    const el = ref.current
    if (!el || typeof ResizeObserver === "undefined") return
    const observer = new ResizeObserver(update)
    observer.observe(el)
    return () => observer.disconnect()
  }, [ref, update])
  return { ...edges, update }
}

/* -------------------------------------------------------------------------------------------------
 * Slots
 * -----------------------------------------------------------------------------------------------*/

function hasChildren(children: React.ReactNode) {
  return React.Children.toArray(children).length > 0
}

/** Slot above the text for an `AttachmentList`. Renders nothing while empty. */
function PromptInputAttachments({ className, children, ...props }: React.ComponentProps<"div">) {
  const { variant } = usePromptInput()
  if (!hasChildren(children)) return null
  return (
    <div
      data-slot="prompt-input-attachments"
      className={cn(slotInset(variant), className)}
      {...props}
    >
      {children}
    </div>
  )
}

/**
 * Header, attachments and toolbar share one inset, so chips, cards and toolbar buttons line up on
 * the same edge, and 8 px chips sit concentric inside the 16 px frame.
 */
function slotInset(variant: PromptInputVariant) {
  return variant === "hero" ? "px-3 pt-3" : "px-2 pt-2"
}

/** Slot above the text for context chips: files, a selection, a URL. Renders nothing while empty. */
function PromptInputHeader({ className, children, ...props }: React.ComponentProps<"div">) {
  const { variant } = usePromptInput()
  if (!hasChildren(children)) return null
  return (
    <div
      data-slot="prompt-input-header"
      className={cn("flex min-w-0 items-center gap-1", slotInset(variant), className)}
      {...props}
    >
      {children}
    </div>
  )
}

/** The row under the text. Put `PromptInputTools` first and `PromptInputActions` last. */
function PromptInputToolbar({ className, ...props }: React.ComponentProps<"div">) {
  const { variant } = usePromptInput()
  return (
    <div
      data-slot="prompt-input-toolbar"
      className={cn(
        "flex min-w-0 flex-wrap items-center justify-between gap-x-2 gap-y-1.5",
        variant === "hero" ? "px-4 pb-3 pt-2" : "px-3 pb-2.5 pt-1",
        className,
      )}
      {...props}
    />
  )
}

/**
 * Leading group: attach, tools menu, mode chips. Wraps cleanly at narrow widths without pushing
 * trailing actions outside the composer frame.
 */
function PromptInputTools({ className, ...props }: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="prompt-input-tools"
      className={cn("flex min-w-0 flex-1 flex-wrap items-center gap-1", className)}
      {...props}
    />
  )
}

/** Trailing group: context meter and send button. Stays cleanly aligned at the right edge. */
function PromptInputActions({ className, ...props }: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="prompt-input-actions"
      className={cn("ms-auto flex shrink-0 items-center gap-1.5", className)}
      {...props}
    />
  )
}

/* -------------------------------------------------------------------------------------------------
 * Controls
 * -----------------------------------------------------------------------------------------------*/

interface PromptInputButtonProps extends ButtonProps {
  /** Accessible name and tooltip for icon-only buttons. */
  tooltip?: string
  /** Shortcut shown in the tooltip, for example `⌘U`. */
  shortcut?: string
}

/** A quiet toolbar button. Icon-only by default; pass text children for a labelled one. */
function PromptInputButton({
  tooltip,
  shortcut,
  size = "icon-md",
  variant = "ghost",
  className,
  ...props
}: PromptInputButtonProps) {
  const button = (
    <Button
      data-slot="prompt-input-button"
      aria-label={props["aria-label"] ?? tooltip}
      size={size}
      variant={variant}
      className={cn(
        size.startsWith("icon") ? "pointer-coarse:size-11" : "pointer-coarse:h-11",
        className,
      )}
      {...props}
    />
  )
  return tooltip ? (
    <Tooltip content={tooltip} shortcut={shortcut}>
      {button}
    </Tooltip>
  ) : (
    button
  )
}

/** Opens the file picker. Results go to `onFiles` on the `PromptInput`. */
function PromptInputAttachButton({
  tooltip = "Attach files",
  children,
  ...props
}: PromptInputButtonProps) {
  const { openFilePicker, acceptsFiles, disabled } = usePromptInput()
  if (!acceptsFiles) return null
  return (
    <PromptInputButton
      tooltip={tooltip}
      disabled={disabled}
      onClick={openFilePicker}
      data-slot="prompt-input-attach"
      {...props}
    >
      {children ?? <PaperclipIcon />}
    </PromptInputButton>
  )
}

/** The send button, wired to the composer: disabled while empty, Stop while streaming. */
function PromptInputSubmit(props: Omit<SendButtonProps, "status" | "empty" | "onStop">) {
  const { status, empty, stop, disabled, variant } = usePromptInput()
  return (
    <SendButton
      status={status}
      empty={empty}
      onStop={stop}
      disabled={disabled}
      size={variant === "hero" ? "lg" : "md"}
      {...props}
    />
  )
}

export type {
  FileSource,
  PromptInputButtonProps,
  PromptInputContextValue,
  PromptInputProps,
  PromptInputStatus,
  PromptInputTextareaProps,
  PromptInputVariant,
}
export {
  PromptInput,
  PromptInputActions,
  PromptInputAttachButton,
  PromptInputAttachments,
  PromptInputButton,
  PromptInputHeader,
  PromptInputSubmit,
  PromptInputTextarea,
  PromptInputToolbar,
  PromptInputTools,
  usePromptInput,
}
