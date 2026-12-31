/**
 * Global Icon Family Shim (`lucide-react` alias target in `vite.config.ts`).
 *
 * Every component across the entire WebUI (Assistant-UI Elements, BeUI Motion, Chat,
 * Sidebar, Dock, Theme Studio, Settings, Memory, Jobs, Gateways) imports icons from
 * `lucide-react`. This shim dynamically renders each icon using the user's selected
 * global Icon Family from `ZenkoIconProvider` (Lucide, PulsoIcon, Iconsax, Hugeicons Animated,
 * ItsHover, Tabler, AiCanvas, Humbleicons, Majesticons, Dooicons).
 *
 * Imports individual ESM files from `lucide-react/dist/esm/icons/*.js` so Vite tree-shakes
 * cleanly and only bundles the exact icons used.
 */
import { forwardRef } from 'react'
import type { LucideIcon, LucideProps } from 'lucide-react'
import { ZenkoIcon, useZenkoIcons } from '@/components/beui/ZenkoIcon'
import { cn } from '@/lib/utils'

import ActivityRaw from 'lucide-react/dist/esm/icons/activity.js'
import ArchiveRaw from 'lucide-react/dist/esm/icons/archive.js'
import ArchiveRestoreRaw from 'lucide-react/dist/esm/icons/archive-restore.js'
import ArrowDownRaw from 'lucide-react/dist/esm/icons/arrow-down.js'
import ArrowDownToLineRaw from 'lucide-react/dist/esm/icons/arrow-down-to-line.js'
import ArrowLeftRaw from 'lucide-react/dist/esm/icons/arrow-left.js'
import ArrowRightRaw from 'lucide-react/dist/esm/icons/arrow-right.js'
import ArrowRightLeftRaw from 'lucide-react/dist/esm/icons/arrow-right-left.js'
import ArrowUpRaw from 'lucide-react/dist/esm/icons/arrow-up.js'
import ArrowUpRightRaw from 'lucide-react/dist/esm/icons/arrow-up-right.js'
import AtSignRaw from 'lucide-react/dist/esm/icons/at-sign.js'
import AudioLinesRaw from 'lucide-react/dist/esm/icons/audio-lines.js'
import BanRaw from 'lucide-react/dist/esm/icons/ban.js'
import BellRaw from 'lucide-react/dist/esm/icons/bell.js'
import BellOffRaw from 'lucide-react/dist/esm/icons/bell-off.js'
import BookOpenRaw from 'lucide-react/dist/esm/icons/book-open.js'
import BookOpenTextRaw from 'lucide-react/dist/esm/icons/book-open-text.js'
import BookmarkRaw from 'lucide-react/dist/esm/icons/bookmark.js'
import BotRaw from 'lucide-react/dist/esm/icons/bot.js'
import BoxRaw from 'lucide-react/dist/esm/icons/box.js'
import BracesRaw from 'lucide-react/dist/esm/icons/braces.js'
import BrainRaw from 'lucide-react/dist/esm/icons/brain.js'
import BriefcaseRaw from 'lucide-react/dist/esm/icons/briefcase.js'
import CalendarCheckRaw from 'lucide-react/dist/esm/icons/calendar-check.js'
import CheckRaw from 'lucide-react/dist/esm/icons/check.js'
import ChevronDownRaw from 'lucide-react/dist/esm/icons/chevron-down.js'
import ChevronLeftRaw from 'lucide-react/dist/esm/icons/chevron-left.js'
import ChevronRightRaw from 'lucide-react/dist/esm/icons/chevron-right.js'
import ChevronUpRaw from 'lucide-react/dist/esm/icons/chevron-up.js'
import ChevronsDownRaw from 'lucide-react/dist/esm/icons/chevrons-down.js'
import ChevronsUpDownRaw from 'lucide-react/dist/esm/icons/chevrons-up-down.js'
import CircleAlertRaw from 'lucide-react/dist/esm/icons/circle-alert.js'
import CircleCheckRaw from 'lucide-react/dist/esm/icons/circle-check.js'
import CircleRaw from 'lucide-react/dist/esm/icons/circle.js'
import CircleXRaw from 'lucide-react/dist/esm/icons/circle-x.js'
import ClockRaw from 'lucide-react/dist/esm/icons/clock.js'
import CodeRaw from 'lucide-react/dist/esm/icons/code.js'
import Columns2Raw from 'lucide-react/dist/esm/icons/columns-2.js'
import CompassRaw from 'lucide-react/dist/esm/icons/compass.js'
import CopyRaw from 'lucide-react/dist/esm/icons/copy.js'
import CornerDownLeftRaw from 'lucide-react/dist/esm/icons/corner-down-left.js'
import CornerRightDownRaw from 'lucide-react/dist/esm/icons/corner-right-down.js'
import CpuRaw from 'lucide-react/dist/esm/icons/cpu.js'
import DatabaseRaw from 'lucide-react/dist/esm/icons/database.js'
import DownloadRaw from 'lucide-react/dist/esm/icons/download.js'
import EarthRaw from 'lucide-react/dist/esm/icons/earth.js'
import EllipsisRaw from 'lucide-react/dist/esm/icons/ellipsis.js'
import ExternalLinkRaw from 'lucide-react/dist/esm/icons/external-link.js'
import EyeRaw from 'lucide-react/dist/esm/icons/eye.js'
import EyeOffRaw from 'lucide-react/dist/esm/icons/eye-off.js'
import FileCodeRaw from 'lucide-react/dist/esm/icons/file-code.js'
import FileCode2Raw from 'lucide-react/dist/esm/icons/file-code-2.js'
import FilePenRaw from 'lucide-react/dist/esm/icons/file-pen.js'
import FilePlusRaw from 'lucide-react/dist/esm/icons/file-plus.js'
import FileRaw from 'lucide-react/dist/esm/icons/file.js'
import FileTextRaw from 'lucide-react/dist/esm/icons/file-text.js'
import FlameRaw from 'lucide-react/dist/esm/icons/flame.js'
import FlaskConicalRaw from 'lucide-react/dist/esm/icons/flask-conical.js'
import FocusRaw from 'lucide-react/dist/esm/icons/focus.js'
import ScissorsRaw from 'lucide-react/dist/esm/icons/scissors.js'
import FolderKanbanRaw from 'lucide-react/dist/esm/icons/folder-kanban.js'
import FolderOpenRaw from 'lucide-react/dist/esm/icons/folder-open.js'
import FolderPlusRaw from 'lucide-react/dist/esm/icons/folder-plus.js'
import FolderRaw from 'lucide-react/dist/esm/icons/folder.js'
import FolderSearchRaw from 'lucide-react/dist/esm/icons/folder-search.js'
import GaugeRaw from 'lucide-react/dist/esm/icons/gauge.js'
import GitBranchRaw from 'lucide-react/dist/esm/icons/git-branch.js'
import GitCommitHorizontalRaw from 'lucide-react/dist/esm/icons/git-commit-horizontal.js'
import GlobeRaw from 'lucide-react/dist/esm/icons/globe.js'
import Grid2x2Raw from 'lucide-react/dist/esm/icons/grid-2x2.js'
import GripHorizontalRaw from 'lucide-react/dist/esm/icons/grip-horizontal.js'
import HistoryRaw from 'lucide-react/dist/esm/icons/history.js'
import ImageRaw from 'lucide-react/dist/esm/icons/image.js'
import InfoRaw from 'lucide-react/dist/esm/icons/info.js'
import KeyRoundRaw from 'lucide-react/dist/esm/icons/key-round.js'
import LayersRaw from 'lucide-react/dist/esm/icons/layers.js'
import LayoutGridRaw from 'lucide-react/dist/esm/icons/layout-grid.js'
import Link2Raw from 'lucide-react/dist/esm/icons/link-2.js'
import ListChecksRaw from 'lucide-react/dist/esm/icons/list-checks.js'
import ListTodoRaw from 'lucide-react/dist/esm/icons/list-todo.js'
import LoaderCircleRaw from 'lucide-react/dist/esm/icons/loader-circle.js'
import LockRaw from 'lucide-react/dist/esm/icons/lock.js'
import LockOpenRaw from 'lucide-react/dist/esm/icons/lock-open.js'
import Maximize2Raw from 'lucide-react/dist/esm/icons/maximize-2.js'
import MessageSquareRaw from 'lucide-react/dist/esm/icons/message-square.js'
import MessageSquareTextRaw from 'lucide-react/dist/esm/icons/message-square-text.js'
import ShrinkRaw from 'lucide-react/dist/esm/icons/shrink.js'
import MinusRaw from 'lucide-react/dist/esm/icons/minus.js'
import MonitorRaw from 'lucide-react/dist/esm/icons/monitor.js'
import MoonRaw from 'lucide-react/dist/esm/icons/moon.js'
import MoveDownRaw from 'lucide-react/dist/esm/icons/move-down.js'
import NetworkRaw from 'lucide-react/dist/esm/icons/network.js'
import PackageRaw from 'lucide-react/dist/esm/icons/package.js'
import PaletteRaw from 'lucide-react/dist/esm/icons/palette.js'
import PanelLeftCloseRaw from 'lucide-react/dist/esm/icons/panel-left-close.js'
import PanelLeftOpenRaw from 'lucide-react/dist/esm/icons/panel-left-open.js'
import PanelRightCloseRaw from 'lucide-react/dist/esm/icons/panel-right-close.js'
import PanelRightOpenRaw from 'lucide-react/dist/esm/icons/panel-right-open.js'
import PanelTopRaw from 'lucide-react/dist/esm/icons/panel-top.js'
import PaperclipRaw from 'lucide-react/dist/esm/icons/paperclip.js'
import PauseRaw from 'lucide-react/dist/esm/icons/pause.js'
import PenLineRaw from 'lucide-react/dist/esm/icons/pen-line.js'
import PencilLineRaw from 'lucide-react/dist/esm/icons/pencil-line.js'
import PencilRaw from 'lucide-react/dist/esm/icons/pencil.js'
import PinRaw from 'lucide-react/dist/esm/icons/pin.js'
import PinOffRaw from 'lucide-react/dist/esm/icons/pin-off.js'
import PipetteRaw from 'lucide-react/dist/esm/icons/pipette.js'
import PlayRaw from 'lucide-react/dist/esm/icons/play.js'
import PlusRaw from 'lucide-react/dist/esm/icons/plus.js'
import QuoteRaw from 'lucide-react/dist/esm/icons/quote.js'
import RefreshCwRaw from 'lucide-react/dist/esm/icons/refresh-cw.js'
import RocketRaw from 'lucide-react/dist/esm/icons/rocket.js'
import RotateCcwRaw from 'lucide-react/dist/esm/icons/rotate-ccw.js'
import RotateCwRaw from 'lucide-react/dist/esm/icons/rotate-cw.js'
import RouteRaw from 'lucide-react/dist/esm/icons/route.js'
import SearchRaw from 'lucide-react/dist/esm/icons/search.js'
import SendRaw from 'lucide-react/dist/esm/icons/send.js'
import SettingsRaw from 'lucide-react/dist/esm/icons/settings.js'
import Share2Raw from 'lucide-react/dist/esm/icons/share-2.js'
import ShapesRaw from 'lucide-react/dist/esm/icons/shapes.js'
import ShieldAlertRaw from 'lucide-react/dist/esm/icons/shield-alert.js'
import ShieldCheckRaw from 'lucide-react/dist/esm/icons/shield-check.js'
import ShieldRaw from 'lucide-react/dist/esm/icons/shield.js'
import ShuffleRaw from 'lucide-react/dist/esm/icons/shuffle.js'
import SigmaRaw from 'lucide-react/dist/esm/icons/sigma.js'
import SlidersHorizontalRaw from 'lucide-react/dist/esm/icons/sliders-horizontal.js'
import SlidersVerticalRaw from 'lucide-react/dist/esm/icons/sliders-vertical.js'
import SmartphoneRaw from 'lucide-react/dist/esm/icons/smartphone.js'
import SparklesRaw from 'lucide-react/dist/esm/icons/sparkles.js'
import SquarePenRaw from 'lucide-react/dist/esm/icons/square-pen.js'
import SquareRaw from 'lucide-react/dist/esm/icons/square.js'
import SquareTerminalRaw from 'lucide-react/dist/esm/icons/square-terminal.js'
import StarRaw from 'lucide-react/dist/esm/icons/star.js'
import Table2Raw from 'lucide-react/dist/esm/icons/table-2.js'
import SunRaw from 'lucide-react/dist/esm/icons/sun.js'
import TerminalRaw from 'lucide-react/dist/esm/icons/terminal.js'
import ThumbsDownRaw from 'lucide-react/dist/esm/icons/thumbs-down.js'
import ThumbsUpRaw from 'lucide-react/dist/esm/icons/thumbs-up.js'
import Trash2Raw from 'lucide-react/dist/esm/icons/trash-2.js'
import TriangleAlertRaw from 'lucide-react/dist/esm/icons/triangle-alert.js'
import TypeRaw from 'lucide-react/dist/esm/icons/type.js'
import Undo2Raw from 'lucide-react/dist/esm/icons/undo-2.js'
import UploadRaw from 'lucide-react/dist/esm/icons/upload.js'
import UserRaw from 'lucide-react/dist/esm/icons/user.js'
import WorkflowRaw from 'lucide-react/dist/esm/icons/workflow.js'
import WrapTextRaw from 'lucide-react/dist/esm/icons/wrap-text.js'
import WrenchRaw from 'lucide-react/dist/esm/icons/wrench.js'
import XRaw from 'lucide-react/dist/esm/icons/x.js'
import ZapRaw from 'lucide-react/dist/esm/icons/zap.js'
import ZoomInRaw from 'lucide-react/dist/esm/icons/zoom-in.js'
import ZoomOutRaw from 'lucide-react/dist/esm/icons/zoom-out.js'
import CircleDashedRaw from 'lucide-react/dist/esm/icons/circle-dashed.js'
import CircleHelpRaw from 'lucide-react/dist/esm/icons/circle-help.js'
import CommandRaw from 'lucide-react/dist/esm/icons/command.js'
import WandSparklesRaw from 'lucide-react/dist/esm/icons/wand-sparkles.js'
import CircleStopRaw from 'lucide-react/dist/esm/icons/circle-stop.js'
import FilePlus2Raw from 'lucide-react/dist/esm/icons/file-plus-2.js'
import GripVerticalRaw from 'lucide-react/dist/esm/icons/grip-vertical.js'
import HandRaw from 'lucide-react/dist/esm/icons/hand.js'
import HourglassRaw from 'lucide-react/dist/esm/icons/hourglass.js'
import ListTreeRaw from 'lucide-react/dist/esm/icons/list-tree.js'
import PlugRaw from 'lucide-react/dist/esm/icons/plug.js'
import Rows2Raw from 'lucide-react/dist/esm/icons/rows-2.js'
import SearchXRaw from 'lucide-react/dist/esm/icons/search-x.js'
import WifiRaw from 'lucide-react/dist/esm/icons/wifi.js'
import GitPullRequestRaw from 'lucide-react/dist/esm/icons/git-pull-request.js'
import Volume2Raw from 'lucide-react/dist/esm/icons/volume-2.js'
import VolumeXRaw from 'lucide-react/dist/esm/icons/volume-x.js'
import MicRaw from 'lucide-react/dist/esm/icons/mic.js'
import MicOffRaw from 'lucide-react/dist/esm/icons/mic-off.js'
import CloudRaw from 'lucide-react/dist/esm/icons/cloud.js'
import CloudDrizzleRaw from 'lucide-react/dist/esm/icons/cloud-drizzle.js'
import CloudFogRaw from 'lucide-react/dist/esm/icons/cloud-fog.js'
import CloudLightningRaw from 'lucide-react/dist/esm/icons/cloud-lightning.js'
import CloudRainRaw from 'lucide-react/dist/esm/icons/cloud-rain.js'
import CloudSnowRaw from 'lucide-react/dist/esm/icons/cloud-snow.js'
import CloudSunRaw from 'lucide-react/dist/esm/icons/cloud-sun.js'
import DropletsRaw from 'lucide-react/dist/esm/icons/droplets.js'
import MusicRaw from 'lucide-react/dist/esm/icons/music.js'
import Settings2Raw from 'lucide-react/dist/esm/icons/settings-2.js'
import SkipBackRaw from 'lucide-react/dist/esm/icons/skip-back.js'
import SkipForwardRaw from 'lucide-react/dist/esm/icons/skip-forward.js'
import StickyNoteRaw from 'lucide-react/dist/esm/icons/sticky-note.js'
import TimerRaw from 'lucide-react/dist/esm/icons/timer.js'
import TrendingDownRaw from 'lucide-react/dist/esm/icons/trending-down.js'
import TrendingUpRaw from 'lucide-react/dist/esm/icons/trending-up.js'
import WindRaw from 'lucide-react/dist/esm/icons/wind.js'
import FilmRaw from 'lucide-react/dist/esm/icons/film.js'
import Redo2Raw from 'lucide-react/dist/esm/icons/redo-2.js'
import SaveRaw from 'lucide-react/dist/esm/icons/save.js'

export type { LucideIcon, LucideProps }

function createThemedIcon(slot: string, Fallback: LucideIcon): LucideIcon {
  const Themed = forwardRef<SVGSVGElement, LucideProps>(function ThemedIcon(
    { size, strokeWidth, className, style, role, 'aria-label': ariaLabel, 'aria-hidden': ariaHidden, ...rest },
    ref,
  ) {
    const activeIcons = useZenkoIcons()
    const pack = activeIcons?.pack || 'lucide'

    if (pack === 'lucide') {
      const effectiveStroke = strokeWidth ?? activeIcons?.stroke_width ?? 1.75
      return (
        <Fallback
          ref={ref}
          size={size}
          strokeWidth={effectiveStroke}
          style={style}
          role={role}
          aria-label={ariaLabel}
          aria-hidden={ariaHidden}
          className={cn('z-icon shrink-0', className)}
          {...rest}
        />
      )
    }

    return (
      <ZenkoIcon
        {...rest}
        ref={ref}
        slot={slot}
        icons={activeIcons}
        size={size}
        strokeWidth={strokeWidth}
        style={style}
        role={role}
        aria-label={ariaLabel}
        aria-hidden={ariaHidden}
        useGlobalSize={false}
        fallbackLucide={Fallback}
        className={className}
      />
    )
  })
  Themed.displayName = `ZenkoThemed(${slot})`
  return Themed as LucideIcon
}

export const Activity = createThemedIcon('activity', ActivityRaw)
export const Archive = createThemedIcon('folder', ArchiveRaw)
export const ArchiveRestore = createThemedIcon('folder', ArchiveRestoreRaw)
export const AlertCircle = createThemedIcon('alertCircle', CircleAlertRaw)
export const AlertCircleIcon = AlertCircle
export const CircleAlert = AlertCircle
export const CircleAlertIcon = AlertCircle
export const AlertTriangle = createThemedIcon('alertTriangle', TriangleAlertRaw)
export const TriangleAlert = AlertTriangle
export const ArrowDown = createThemedIcon('arrowDown', ArrowDownRaw)
export const ArrowDownToLine = createThemedIcon('arrowDownToLine', ArrowDownToLineRaw)
export const ArrowLeft = createThemedIcon('arrowLeft', ArrowLeftRaw)
export const ArrowRight = createThemedIcon('arrowRight', ArrowRightRaw)
export const ArrowRightIcon = ArrowRight
export const ArrowRightLeft = createThemedIcon('arrowRightLeft', ArrowRightLeftRaw)
export const ArrowUp = createThemedIcon('arrowUp', ArrowUpRaw)
export const ArrowUpRight = createThemedIcon('arrowUpRight', ArrowUpRightRaw)
export const AtSign = createThemedIcon('search', AtSignRaw)
export const Ban = createThemedIcon('ban', BanRaw)
export const Bell = createThemedIcon('bell', BellRaw)
export const BellOff = createThemedIcon('bell', BellOffRaw)
export const BookOpen = createThemedIcon('memory', BookOpenRaw)
export const BookOpenText = createThemedIcon('memory', BookOpenTextRaw)
export const Bookmark = createThemedIcon('fileText', BookmarkRaw)
export const Bot = createThemedIcon('bot', BotRaw)
export const Box = createThemedIcon('package', BoxRaw)
export const Braces = createThemedIcon('braces', BracesRaw)
export const BrainIcon = createThemedIcon('brain', BrainRaw)
export const Brain = BrainIcon
export const Briefcase = createThemedIcon('folder', BriefcaseRaw)
export const CalendarCheck = createThemedIcon('calendar', CalendarCheckRaw)
export const Check = createThemedIcon('check', CheckRaw)
export const CheckIcon = Check
export const CheckCircle2 = createThemedIcon('checkCircle', CircleCheckRaw)
export const CircleCheck = CheckCircle2
export const ChevronDown = createThemedIcon('chevronDown', ChevronDownRaw)
export const ChevronDownIcon = ChevronDown
export const ChevronLeft = createThemedIcon('chevronLeft', ChevronLeftRaw)
export const ChevronRight = createThemedIcon('chevronRight', ChevronRightRaw)
export const ChevronRightIcon = ChevronRight
export const ChevronUp = createThemedIcon('chevronUp', ChevronUpRaw)
export const ChevronUpIcon = ChevronUp
export const ChevronsDown = createThemedIcon('chevronDown', ChevronsDownRaw)
export const ChevronsUpDown = createThemedIcon('chevronDown', ChevronsUpDownRaw)
export const Circle = createThemedIcon('circle', CircleRaw)
export const CircleX = createThemedIcon('circleX', CircleXRaw)
export const Clock = createThemedIcon('clock', ClockRaw)
export const Code = createThemedIcon('fileCode', CodeRaw)
export const Columns2 = createThemedIcon('grid', Columns2Raw)
export const Compass = createThemedIcon('globe', CompassRaw)
export const Copy = createThemedIcon('copy', CopyRaw)
export const CopyIcon = Copy
export const CornerDownLeft = createThemedIcon('cornerDownLeft', CornerDownLeftRaw)
export const CornerRightDown = createThemedIcon('arrowDown', CornerRightDownRaw)
export const Cpu = createThemedIcon('cpu', CpuRaw)
export const Database = createThemedIcon('grid', DatabaseRaw)
export const Download = createThemedIcon('download', DownloadRaw)
export const Edit3 = createThemedIcon('edit', PenLineRaw)
export const Pencil = createThemedIcon('edit', PencilRaw)
export const PencilLine = createThemedIcon('edit', PencilLineRaw)
export const EllipsisIcon = createThemedIcon('ellipsis', EllipsisRaw)
export const ExternalLink = createThemedIcon('externalLink', ExternalLinkRaw)
export const Eye = createThemedIcon('eye', EyeRaw)
export const EyeOff = createThemedIcon('eyeOff', EyeOffRaw)
export const FileCode = createThemedIcon('fileCode', FileCodeRaw)
export const FileCode2 = createThemedIcon('fileCode', FileCode2Raw)
export const FilePen = createThemedIcon('edit', FilePenRaw)
export const FilePlus = createThemedIcon('file', FilePlusRaw)
export const FileIcon = createThemedIcon('file', FileRaw)
export const FileText = createThemedIcon('fileText', FileTextRaw)
export const Flame = createThemedIcon('zap', FlameRaw)
export const FlaskConical = createThemedIcon('sparkle', FlaskConicalRaw)
export const Focus = createThemedIcon('search', FocusRaw)
export const Scissors = createThemedIcon('edit', ScissorsRaw)
export const Folder = createThemedIcon('folder', FolderRaw)
export const FolderIcon = Folder
export const FolderKanban = createThemedIcon('folderKanban', FolderKanbanRaw)
export const FolderOpen = createThemedIcon('folder', FolderOpenRaw)
export const FolderPlus = createThemedIcon('folderPlus', FolderPlusRaw)
export const FolderSearch = createThemedIcon('folderSearch', FolderSearchRaw)
export const Gauge = createThemedIcon('gauge', GaugeRaw)
export const GitBranch = createThemedIcon('branch', GitBranchRaw)
export const GitCommitHorizontal = createThemedIcon('gitCommit', GitCommitHorizontalRaw)
export const Globe = createThemedIcon('globe', GlobeRaw)
export const Globe2 = createThemedIcon('globe', EarthRaw)
export const Grid2x2 = createThemedIcon('grid', Grid2x2Raw)
export const GripHorizontal = createThemedIcon('gripHorizontal', GripHorizontalRaw)
export const History = createThemedIcon('history', HistoryRaw)
export const ImageIcon = createThemedIcon('image', ImageRaw)
export const Image = ImageIcon
export const Info = createThemedIcon('info', InfoRaw)
export const KeyRound = createThemedIcon('keyRound', KeyRoundRaw)
export const KeyRoundIcon = KeyRound
export const Layers = createThemedIcon('grid', LayersRaw)
export const LayoutGrid = createThemedIcon('grid', LayoutGridRaw)
export const Link2 = createThemedIcon('externalLink', Link2Raw)
export const ListChecks = createThemedIcon('listChecks', ListChecksRaw)
export const ListTodo = createThemedIcon('listTodo', ListTodoRaw)
export const LoaderCircle = createThemedIcon('loader', LoaderCircleRaw)
export const Loader2 = LoaderCircle
export const Loader2Icon = LoaderCircle
export const Lock = createThemedIcon('shield', LockRaw)
export const LockOpen = createThemedIcon('shieldCheck', LockOpenRaw)
export const Unlock = LockOpen
export const MoreHorizontal = createThemedIcon('ellipsis', EllipsisRaw)
export const Maximize2 = createThemedIcon('externalLink', Maximize2Raw)
export const MessageSquare = createThemedIcon('chat', MessageSquareRaw)
export const Minus = createThemedIcon('minus', MinusRaw)
export const MinusIcon = Minus
export const Monitor = createThemedIcon('grid', MonitorRaw)
export const Moon = createThemedIcon('moon', MoonRaw)
export const MoveDown = createThemedIcon('arrowDown', MoveDownRaw)
export const Network = createThemedIcon('graph', NetworkRaw)
export const Package = createThemedIcon('package', PackageRaw)
export const Palette = createThemedIcon('palette', PaletteRaw)
export const PanelLeftClose = createThemedIcon('panelLeftClose', PanelLeftCloseRaw)
export const PanelLeftOpen = createThemedIcon('panelLeftOpen', PanelLeftOpenRaw)
export const PanelRightClose = createThemedIcon('panelRightClose', PanelRightCloseRaw)
export const PanelRightOpen = createThemedIcon('panelRightOpen', PanelRightOpenRaw)
export const PanelTop = createThemedIcon('grid', PanelTopRaw)
export const Paperclip = createThemedIcon('attach', PaperclipRaw)
export const Pause = createThemedIcon('pause', PauseRaw)
export const Pin = createThemedIcon('pin', PinRaw)
export const PinOff = createThemedIcon('pinOff', PinOffRaw)
export const Pipette = createThemedIcon('pipette', PipetteRaw)
export const PlayIcon = createThemedIcon('play', PlayRaw)
export const Play = PlayIcon
export const Plus = createThemedIcon('plus', PlusRaw)
export const Quote = createThemedIcon('quote', QuoteRaw)
export const RefreshCw = createThemedIcon('refreshCw', RefreshCwRaw)
export const RefreshCwIcon = RefreshCw
export const Rocket = createThemedIcon('zap', RocketRaw)
export const RotateCwIcon = createThemedIcon('refreshCw', RotateCwRaw)
export const RotateCcw = createThemedIcon('rotateCcw', RotateCcwRaw)
export const Route = createThemedIcon('branch', RouteRaw)
export const Search = createThemedIcon('search', SearchRaw)
export const Smartphone = createThemedIcon('grid', SmartphoneRaw)
export const SearchIcon = Search
export const Send = createThemedIcon('send', SendRaw)
export const Settings = createThemedIcon('settings', SettingsRaw)
export const Share2 = createThemedIcon('graph', Share2Raw)
export const Shapes = createThemedIcon('grid', ShapesRaw)
export const Shield = createThemedIcon('shield', ShieldRaw)
export const ShieldAlert = createThemedIcon('shieldAlert', ShieldAlertRaw)
export const ShieldCheck = createThemedIcon('shieldCheck', ShieldCheckRaw)
export const Shuffle = createThemedIcon('refreshCw', ShuffleRaw)
export const Sigma = createThemedIcon('sigma', SigmaRaw)
export const Sliders = createThemedIcon('sliders', SlidersVerticalRaw)
export const SlidersHorizontal = createThemedIcon('sliders', SlidersHorizontalRaw)
export const Sparkles = createThemedIcon('sparkle', SparklesRaw)
export const Square = createThemedIcon('stop', SquareRaw)
export const SquareIcon = Square
export const SquarePen = createThemedIcon('edit', SquarePenRaw)
export const SquareTerminal = createThemedIcon('terminal', SquareTerminalRaw)
export const Table2 = createThemedIcon('table', Table2Raw)
export const Terminal = createThemedIcon('terminal', TerminalRaw)
export const Sun = createThemedIcon('sun', SunRaw)
export const ThumbsDown = createThemedIcon('thumbsDown', ThumbsDownRaw)
export const ThumbsDownIcon = ThumbsDown
export const ThumbsUp = createThemedIcon('thumbsUp', ThumbsUpRaw)
export const ThumbsUpIcon = ThumbsUp
export const Trash2 = createThemedIcon('trash', Trash2Raw)
export const Type = createThemedIcon('type', TypeRaw)
export const Undo2 = createThemedIcon('rotateCcw', Undo2Raw)
export const Upload = createThemedIcon('upload', UploadRaw)
export const User = createThemedIcon('user', UserRaw)
export const Workflow = createThemedIcon('workflow', WorkflowRaw)
export const WrapText = createThemedIcon('wrapText', WrapTextRaw)
export const Wrench = createThemedIcon('wrench', WrenchRaw)
export const X = createThemedIcon('x', XRaw)
export const XIcon = X
export const Zap = createThemedIcon('zap', ZapRaw)
export const ZoomIn = createThemedIcon('plus', ZoomInRaw)
export const ZoomOut = createThemedIcon('minus', ZoomOutRaw)
export const CircleDashed = createThemedIcon('circle', CircleDashedRaw)
export const CircleHelp = createThemedIcon('info', CircleHelpRaw)
export const Command = createThemedIcon('terminal', CommandRaw)
export const WandSparkles = createThemedIcon('sparkle', WandSparklesRaw)
export const Wand2 = WandSparkles
export const CircleStop = createThemedIcon('stop', CircleStopRaw)
export const FilePlus2 = createThemedIcon('file', FilePlus2Raw)
export const GripVertical = createThemedIcon('gripHorizontal', GripVerticalRaw)
export const Hand = createThemedIcon('shield', HandRaw)
export const Hourglass = createThemedIcon('clock', HourglassRaw)
export const ListTree = createThemedIcon('branch', ListTreeRaw)
export const Plug = createThemedIcon('plug', PlugRaw)
export const RotateCw = RotateCwIcon
export const Rows2 = createThemedIcon('grid', Rows2Raw)
export const SearchX = createThemedIcon('search', SearchXRaw)
export const Wifi = createThemedIcon('globe', WifiRaw)
export const GitPullRequest = createThemedIcon('branch', GitPullRequestRaw)
export const MessageSquareText = createThemedIcon('chat', MessageSquareTextRaw)
export const Shrink = createThemedIcon('minus', ShrinkRaw)
export const Volume2: LucideIcon = forwardRef<SVGSVGElement, LucideProps>(function Volume2Icon(
  props,
  ref,
) {
  return <Volume2Raw ref={ref} {...props} />
})
export const VolumeX: LucideIcon = forwardRef<SVGSVGElement, LucideProps>(function VolumeXIcon(
  props,
  ref,
) {
  return <VolumeXRaw ref={ref} {...props} />
})
export const Mic: LucideIcon = forwardRef<SVGSVGElement, LucideProps>(function MicIcon(props, ref) {
  return <MicRaw ref={ref} {...props} />
})
export const MicOff: LucideIcon = forwardRef<SVGSVGElement, LucideProps>(function MicOffIcon(
  props,
  ref,
) {
  return <MicOffRaw ref={ref} {...props} />
})

function createDirectIcon(name: string, Raw: LucideIcon): LucideIcon {
  const Direct = forwardRef<SVGSVGElement, LucideProps>(function DirectIcon(
    { strokeWidth, className, ...props },
    ref,
  ) {
    const activeIcons = useZenkoIcons()
    return (
      <Raw
        ref={ref}
        strokeWidth={strokeWidth ?? activeIcons?.stroke_width ?? 1.75}
        className={cn('z-icon shrink-0', className)}
        {...props}
      />
    )
  })
  Direct.displayName = `ZenkoDirect(${name})`
  return Direct as LucideIcon
}

export const AudioLines = createDirectIcon('AudioLines', AudioLinesRaw)
export const Cloud = createDirectIcon('Cloud', CloudRaw)
export const CloudDrizzle = createDirectIcon('CloudDrizzle', CloudDrizzleRaw)
export const CloudFog = createDirectIcon('CloudFog', CloudFogRaw)
export const CloudLightning = createDirectIcon('CloudLightning', CloudLightningRaw)
export const CloudRain = createDirectIcon('CloudRain', CloudRainRaw)
export const CloudSnow = createDirectIcon('CloudSnow', CloudSnowRaw)
export const CloudSun = createDirectIcon('CloudSun', CloudSunRaw)
export const Droplets = createDirectIcon('Droplets', DropletsRaw)
export const Music = createDirectIcon('Music', MusicRaw)
export const Settings2 = createThemedIcon('sliders', Settings2Raw)
export const SkipBack = createDirectIcon('SkipBack', SkipBackRaw)
export const SkipForward = createDirectIcon('SkipForward', SkipForwardRaw)
export const Star = createDirectIcon('Star', StarRaw)
export const StickyNote = createDirectIcon('StickyNote', StickyNoteRaw)
export const Timer = createDirectIcon('Timer', TimerRaw)
export const TrendingDown = createDirectIcon('TrendingDown', TrendingDownRaw)
export const TrendingUp = createDirectIcon('TrendingUp', TrendingUpRaw)
export const Wind = createDirectIcon('Wind', WindRaw)
export const Film = createDirectIcon('Film', FilmRaw)
export const Redo2 = createDirectIcon('Redo2', Redo2Raw)
export const Save = createDirectIcon('Save', SaveRaw)
