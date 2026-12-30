/**
 * Crisp declarative ZCraft document format icons supporting both semantic colored icons
 * and non-colored monochrome / theme-accent / soft-tile modes controlled via Studio Customization.
 */
import { cn } from '@/lib/utils'

export type ZCraftIconStyle = 'colored' | 'monochrome' | 'theme_accent' | 'soft_tile'
export type ZCraftCardVariant = 'chatgpt_minimal' | 'soft_pill' | 'hairline_row' | 'accent_rail'

type GlyphKind =
  | 'pdf'
  | 'slides'
  | 'doc'
  | 'sheet'
  | 'archive'
  | 'web'
  | 'code'
  | 'image'
  | 'video'
  | 'audio'
  | 'model3d'
  | 'launcher'
  | 'file'

export interface ZCraftFormatDescriptor {
  kind: GlyphKind
  label: string
  shortTag: string
  coloredBg: string
  coloredFg: string
}

const DEFAULT_DESCRIPTOR: ZCraftFormatDescriptor = {
  kind: 'file',
  label: 'Document',
  shortTag: 'DOC',
  coloredBg: '#475569',
  coloredFg: '#ffffff',
}

const FORMAT_DESCRIPTORS: Readonly<Record<string, ZCraftFormatDescriptor>> = {
  pdf: {
    kind: 'pdf',
    label: 'PDF',
    shortTag: 'PDF',
    coloredBg: '#dc2626',
    coloredFg: '#ffffff',
  },
  pptx: {
    kind: 'slides',
    label: 'PowerPoint',
    shortTag: 'PPT',
    coloredBg: '#ea5829',
    coloredFg: '#ffffff',
  },
  ppt: {
    kind: 'slides',
    label: 'PowerPoint',
    shortTag: 'PPT',
    coloredBg: '#ea5829',
    coloredFg: '#ffffff',
  },
  odp: {
    kind: 'slides',
    label: 'Presentation',
    shortTag: 'ODP',
    coloredBg: '#ea5829',
    coloredFg: '#ffffff',
  },
  docx: {
    kind: 'doc',
    label: 'Word',
    shortTag: 'DOC',
    coloredBg: '#2563eb',
    coloredFg: '#ffffff',
  },
  doc: {
    kind: 'doc',
    label: 'Word',
    shortTag: 'DOC',
    coloredBg: '#2563eb',
    coloredFg: '#ffffff',
  },
  odt: {
    kind: 'doc',
    label: 'Document',
    shortTag: 'ODT',
    coloredBg: '#2563eb',
    coloredFg: '#ffffff',
  },
  rtf: {
    kind: 'doc',
    label: 'Rich Text',
    shortTag: 'RTF',
    coloredBg: '#2563eb',
    coloredFg: '#ffffff',
  },
  xlsx: {
    kind: 'sheet',
    label: 'Spreadsheet',
    shortTag: 'XLS',
    coloredBg: '#16a34a',
    coloredFg: '#ffffff',
  },
  xls: {
    kind: 'sheet',
    label: 'Spreadsheet',
    shortTag: 'XLS',
    coloredBg: '#16a34a',
    coloredFg: '#ffffff',
  },
  ods: {
    kind: 'sheet',
    label: 'Spreadsheet',
    shortTag: 'ODS',
    coloredBg: '#16a34a',
    coloredFg: '#ffffff',
  },
  csv: {
    kind: 'sheet',
    label: 'CSV Data',
    shortTag: 'CSV',
    coloredBg: '#16a34a',
    coloredFg: '#ffffff',
  },
  zip: {
    kind: 'archive',
    label: 'Archive',
    shortTag: 'ZIP',
    coloredBg: '#d97706',
    coloredFg: '#ffffff',
  },
  epub: {
    kind: 'doc',
    label: 'eBook',
    shortTag: 'EPUB',
    coloredBg: '#7c3aed',
    coloredFg: '#ffffff',
  },
  md: {
    kind: 'file',
    label: 'Markdown',
    shortTag: 'MD',
    coloredBg: '#475569',
    coloredFg: '#ffffff',
  },
  markdown: {
    kind: 'file',
    label: 'Markdown',
    shortTag: 'MD',
    coloredBg: '#475569',
    coloredFg: '#ffffff',
  },
  web: {
    kind: 'web',
    label: 'Website',
    shortTag: 'WEB',
    coloredBg: '#0284c7',
    coloredFg: '#ffffff',
  },
  html: {
    kind: 'code',
    label: 'HTML',
    shortTag: 'HTML',
    coloredBg: '#ea580c',
    coloredFg: '#ffffff',
  },
  json: {
    kind: 'code',
    label: 'JSON',
    shortTag: 'JSON',
    coloredBg: '#4f46e5',
    coloredFg: '#ffffff',
  },
  rs: {
    kind: 'code',
    label: 'Rust',
    shortTag: 'RS',
    coloredBg: '#c2410c',
    coloredFg: '#ffffff',
  },
  ts: {
    kind: 'code',
    label: 'TypeScript',
    shortTag: 'TS',
    coloredBg: '#2563eb',
    coloredFg: '#ffffff',
  },
  tsx: {
    kind: 'code',
    label: 'TypeScript JSX',
    shortTag: 'TSX',
    coloredBg: '#2563eb',
    coloredFg: '#ffffff',
  },
  py: {
    kind: 'code',
    label: 'Python',
    shortTag: 'PY',
    coloredBg: '#0d9488',
    coloredFg: '#ffffff',
  },
  png: {
    kind: 'image',
    label: 'Image',
    shortTag: 'PNG',
    coloredBg: '#9333ea',
    coloredFg: '#ffffff',
  },
  jpg: {
    kind: 'image',
    label: 'Image',
    shortTag: 'JPG',
    coloredBg: '#9333ea',
    coloredFg: '#ffffff',
  },
  jpeg: {
    kind: 'image',
    label: 'Image',
    shortTag: 'JPG',
    coloredBg: '#9333ea',
    coloredFg: '#ffffff',
  },
  webp: {
    kind: 'image',
    label: 'Image',
    shortTag: 'WEBP',
    coloredBg: '#9333ea',
    coloredFg: '#ffffff',
  },
  svg: {
    kind: 'image',
    label: 'Vector SVG',
    shortTag: 'SVG',
    coloredBg: '#9333ea',
    coloredFg: '#ffffff',
  },
  gif: {
    kind: 'image',
    label: 'Animated GIF',
    shortTag: 'GIF',
    coloredBg: '#9333ea',
    coloredFg: '#ffffff',
  },
  apng: {
    kind: 'image',
    label: 'Animated PNG',
    shortTag: 'APNG',
    coloredBg: '#9333ea',
    coloredFg: '#ffffff',
  },
  mp4: {
    kind: 'video',
    label: 'MP4 Video',
    shortTag: 'MP4',
    coloredBg: '#ea5829',
    coloredFg: '#ffffff',
  },
  m4v: {
    kind: 'video',
    label: 'MP4 Video',
    shortTag: 'M4V',
    coloredBg: '#ea5829',
    coloredFg: '#ffffff',
  },
  webm: {
    kind: 'video',
    label: 'WebM Video',
    shortTag: 'WEBM',
    coloredBg: '#ea5829',
    coloredFg: '#ffffff',
  },
  glb: {
    kind: 'model3d',
    label: '3D glTF Model',
    shortTag: 'GLB',
    coloredBg: '#ea5829',
    coloredFg: '#ffffff',
  },
  gltf: {
    kind: 'model3d',
    label: '3D glTF Scene',
    shortTag: 'GLTF',
    coloredBg: '#ea5829',
    coloredFg: '#ffffff',
  },
  obj: {
    kind: 'model3d',
    label: '3D OBJ Mesh',
    shortTag: 'OBJ',
    coloredBg: '#ea5829',
    coloredFg: '#ffffff',
  },
  stl: {
    kind: 'model3d',
    label: '3D STL Mesh',
    shortTag: 'STL',
    coloredBg: '#ea5829',
    coloredFg: '#ffffff',
  },
  '3mf': {
    kind: 'model3d',
    label: '3MF 3D Model',
    shortTag: '3MF',
    coloredBg: '#ea5829',
    coloredFg: '#ffffff',
  },
  blend: {
    kind: 'model3d',
    label: 'Blender Project',
    shortTag: 'BLEND',
    coloredBg: '#ea5829',
    coloredFg: '#ffffff',
  },
  blend1: {
    kind: 'model3d',
    label: 'Blender Backup',
    shortTag: 'BLEND',
    coloredBg: '#ea5829',
    coloredFg: '#ffffff',
  },
  blend2: {
    kind: 'model3d',
    label: 'Blender Backup',
    shortTag: 'BLEND',
    coloredBg: '#ea5829',
    coloredFg: '#ffffff',
  },
  launcher: {
    kind: 'launcher',
    label: 'Preview Hub',
    shortTag: 'HUB',
    coloredBg: '#ea5829',
    coloredFg: '#ffffff',
  },
  mov: {
    kind: 'video',
    label: 'QuickTime Video',
    shortTag: 'MOV',
    coloredBg: '#ea5829',
    coloredFg: '#ffffff',
  },
  mkv: {
    kind: 'video',
    label: 'Matroska Video',
    shortTag: 'MKV',
    coloredBg: '#ea5829',
    coloredFg: '#ffffff',
  },
  wav: {
    kind: 'audio',
    label: 'Broadcast WAV Audio',
    shortTag: 'WAV',
    coloredBg: '#ea5829',
    coloredFg: '#ffffff',
  },
  mp3: {
    kind: 'audio',
    label: 'MP3 Audio',
    shortTag: 'MP3',
    coloredBg: '#ea5829',
    coloredFg: '#ffffff',
  },
  ogg: {
    kind: 'audio',
    label: 'OGG Audio',
    shortTag: 'OGG',
    coloredBg: '#ea5829',
    coloredFg: '#ffffff',
  },
  opus: {
    kind: 'audio',
    label: 'Opus Audio',
    shortTag: 'OPUS',
    coloredBg: '#ea5829',
    coloredFg: '#ffffff',
  },
  flac: {
    kind: 'audio',
    label: 'Lossless FLAC',
    shortTag: 'FLAC',
    coloredBg: '#ea5829',
    coloredFg: '#ffffff',
  },
  m4a: {
    kind: 'audio',
    label: 'M4A Audio',
    shortTag: 'M4A',
    coloredBg: '#ea5829',
    coloredFg: '#ffffff',
  },
  aac: {
    kind: 'audio',
    label: 'AAC Audio',
    shortTag: 'AAC',
    coloredBg: '#ea5829',
    coloredFg: '#ffffff',
  },
  otio: {
    kind: 'code',
    label: 'OpenTimelineIO',
    shortTag: 'OTIO',
    coloredBg: '#475569',
    coloredFg: '#ffffff',
  },
}

export function getZCraftFormatDescriptor(ext: string): ZCraftFormatDescriptor {
  return FORMAT_DESCRIPTORS[ext.trim().toLowerCase()] ?? DEFAULT_DESCRIPTOR
}

function FormatGlyphSvg({ kind, className }: { kind: GlyphKind; className?: string }) {
  switch (kind) {
    case 'pdf':
      return (
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.85" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" className={className}>
          <path d="M14 2H7a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V7z" />
          <path d="M14 2v5h5" />
          <path d="M8.5 14.5c1.8 0 3.5-.7 4.8-2.2 1.1-1.3.4-2.5-.6-1.8-.9.6-.7 2.5.4 3.7 1 1 2.2 1.3 3.4 1.1" />
        </svg>
      )
    case 'slides':
      return (
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.85" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" className={className}>
          <rect x="3" y="4" width="18" height="12" rx="2" />
          <path d="M7 9h6" />
          <path d="M7 12h4" />
          <circle cx="16.5" cy="10.5" r="2" />
          <path d="M12 16v4" />
          <path d="M8.5 20h7" />
        </svg>
      )
    case 'doc':
      return (
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.85" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" className={className}>
          <path d="M14 2H7a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V7z" />
          <path d="M14 2v5h5" />
          <path d="M8.5 12.5h7" />
          <path d="M8.5 16h5.5" />
          <path d="M8.5 9h2.5" />
        </svg>
      )
    case 'sheet':
      return (
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.85" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" className={className}>
          <rect x="3" y="4" width="18" height="16" rx="2" />
          <path d="M3 10h18" />
          <path d="M3 15h18" />
          <path d="M9.5 4v16" />
          <path d="M15.5 10v10" />
        </svg>
      )
    case 'archive':
      return (
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.85" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" className={className}>
          <rect x="3" y="4" width="18" height="4" rx="1" />
          <path d="M5 8v10a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8" />
          <path d="M10 12h4" />
        </svg>
      )
    case 'web':
      return (
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.85" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" className={className}>
          <circle cx="12" cy="12" r="9" />
          <path d="M3.6 9h16.8" />
          <path d="M3.6 15h16.8" />
          <path d="M12 3a13 13 0 0 1 0 18" />
          <path d="M12 3a13 13 0 0 0 0 18" />
        </svg>
      )
    case 'code':
      return (
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.85" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" className={className}>
          <path d="m8 9-4 3 4 3" />
          <path d="m16 9 4 3-4 3" />
          <path d="m13.5 5.5-3 13" />
        </svg>
      )
    case 'image':
      return (
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.85" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" className={className}>
          <rect x="3" y="4" width="18" height="16" rx="2" />
          <circle cx="9" cy="10" r="1.5" />
          <path d="m21 15-4.5-4.5L7 20" />
        </svg>
      )
    case 'video':
      return (
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.85" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" className={className}>
          <rect x="3" y="5" width="18" height="14" rx="2" />
          <polygon points="10 9 16 12 10 15 10 9" fill="currentColor" stroke="none" />
        </svg>
      )
    case 'audio':
      return (
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.85" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" className={className}>
          <path d="M4 10v4" />
          <path d="M8 7v10" />
          <path d="M12 4v16" />
          <path d="M16 7v10" />
          <path d="M20 10v4" />
        </svg>
      )
    case 'model3d':
      return (
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.85" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" className={className}>
          <path d="M12 3 4 7.5v9L12 21l8-4.5v-9L12 3z" />
          <path d="M12 12 4 7.5" />
          <path d="M12 12l8-4.5" />
          <path d="M12 12v9" />
        </svg>
      )
    case 'launcher':
      return (
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.85" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" className={className}>
          <rect x="3" y="4" width="18" height="16" rx="2" />
          <path d="M9 4v16" />
          <path d="M13 10h4" />
          <path d="M13 14h3" />
        </svg>
      )
    default:
      return (
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.85" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" className={className}>
          <path d="M14 2H7a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V7z" />
          <path d="M14 2v5h5" />
        </svg>
      )
  }
}

export function ZCraftFileIcon({
  ext,
  iconStyle = 'colored',
  size = 'md',
  className,
}: {
  ext: string
  iconStyle?: ZCraftIconStyle
  size?: 'sm' | 'md'
  className?: string
}) {
  const desc = getZCraftFormatDescriptor(ext)
  const boxCls = size === 'sm' ? 'size-7 rounded-md' : 'size-9 rounded-lg'
  const svgCls = size === 'sm' ? 'size-3.5' : 'size-[18px]'

  if (iconStyle === 'colored') {
    return (
      <span
        data-zcraft-icon-style="colored"
        style={{ backgroundColor: desc.coloredBg, color: desc.coloredFg }}
        className={cn(
          'inline-flex shrink-0 items-center justify-center shadow-[inset_0_1px_0_rgba(255,255,255,0.22)] transition-transform duration-150',
          boxCls,
          className,
        )}
      >
        <FormatGlyphSvg kind={desc.kind} className={svgCls} />
      </span>
    )
  }

  if (iconStyle === 'theme_accent') {
    return (
      <span
        data-zcraft-icon-style="theme_accent"
        style={{
          backgroundColor: 'color-mix(in srgb, var(--accent) 13%, transparent)',
          color: 'var(--accent)',
        }}
        className={cn(
          'inline-flex shrink-0 items-center justify-center border border-[var(--accent)]/25 transition-colors duration-150',
          boxCls,
          className,
        )}
      >
        <FormatGlyphSvg kind={desc.kind} className={svgCls} />
      </span>
    )
  }

  if (iconStyle === 'soft_tile') {
    return (
      <span
        data-zcraft-icon-style="soft_tile"
        className={cn(
          'inline-flex shrink-0 items-center justify-center border border-[var(--border)] bg-[var(--bg)] text-[var(--fg)] transition-colors duration-150',
          boxCls,
          className,
        )}
      >
        <FormatGlyphSvg kind={desc.kind} className={svgCls} />
      </span>
    )
  }

  return (
    <span
      data-zcraft-icon-style="monochrome"
      className={cn(
        'inline-flex shrink-0 items-center justify-center text-[var(--muted)] transition-colors duration-150 group-hover:text-[var(--fg)]',
        size === 'sm' ? 'size-6' : 'size-8',
        className,
      )}
    >
      <FormatGlyphSvg kind={desc.kind} className={size === 'sm' ? 'size-4' : 'size-5'} />
    </span>
  )
}
