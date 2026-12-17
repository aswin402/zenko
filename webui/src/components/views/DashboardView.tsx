import { useCallback, useEffect, useMemo, useState } from 'react'
import type { EChartsCoreOption } from 'echarts/core'
import { RecapCard } from 'motion-brew/recap-card'
import {
  Activity,
  ArrowLeft,
  Bookmark,
  Brain,
  Clock,
  Compass,
  Cpu,
  Database,
  KeyRound,
  Lock,
  Palette,
  Plug,
  RefreshCw,
  ShieldCheck,
  Sparkles,
  Terminal,
  Zap,
} from 'lucide-react'
import { api, escapeHtml, formatBytes, formatCompactTokens } from '@/lib/api'
import type {
  BackgroundJob,
  DaemonTelemetry,
  DailyActivityPoint,
  DashboardAnalytics,
  LogCategoryMeta,
  LogEntry,
  SubagentRecord,
  SubagentRoleDescriptor,
  TaskKindMeta,
  UiCustomization,
} from '@/lib/types'
import { cn } from '@/lib/utils'
import { MarkerHighlight } from '@/components/aimran/marker-highlight'
import { Stretchtext } from '@/components/aimran/stretchtext'
import { ZenkoFoxLogo } from '@/components/beui/ZenkoFoxLogo'
import {
  ZenkoChart,
  buildAccentHeatmapRamp,
  hexWithAlpha,
  readZenkoChartPalette,
  type ZenkoChartPalette,
} from '@/components/charts/ZenkoChart'
import { ActivityGrid } from '@/components/motion-brew/activity-grid'
import { MixChart } from '@/components/motion-brew/mix-chart'
import { QuotaGauge } from '@/components/motion-brew/quota-gauge'
import { UsageRing } from '@/components/motion-brew/usage-ring'
import { BeuiApiKeysManager } from '@/components/beui-pro/api-keys'
import { UiArcUsageMeter } from '@/components/uiarc/usage-meter'
import { Faq as RareFaq, type FaqItem } from '@/components/rareui/faq'
import { CompactScrollArea } from '@/components/ui/CompactScrollArea'
import { ZenkoTooltip } from '@/components/ui/Tooltip'
import { UiStacksAgentRoster } from '@/components/uistacks'
import { ChatCnHandoff, ChatCnSubagent } from '@/components/chatcn'

const VAULT_SLOT_CATEGORY_RULES: readonly { match: string; tag: string }[] = [
  { match: 'TOKEN', tag: 'Auth' },
  { match: 'SECRET', tag: 'Auth' },
  { match: 'ADMIN', tag: 'Auth' },
  { match: 'TELEGRAM', tag: 'Gateway' },
  { match: 'DISCORD', tag: 'Gateway' },
  { match: 'SLACK', tag: 'Gateway' },
  { match: 'WHATSAPP', tag: 'Gateway' },
  { match: 'API_KEY', tag: 'Provider' },
]

function classifyVaultSlot(name: string): string {
  const upper = name.toUpperCase()
  const hit = VAULT_SLOT_CATEGORY_RULES.find((rule) => upper.includes(rule.match))
  return hit ? hit.tag : 'Vault'
}

function formatUptime(secs: number): string {
  if (secs < 60) return `${secs}s`
  const mins = Math.floor(secs / 60)
  if (mins < 60) return `${mins}m`
  const hrs = Math.floor(mins / 60)
  if (hrs < 24) return `${hrs}h ${mins % 60}m`
  const days = Math.floor(hrs / 24)
  return `${days}d ${hrs % 24}h`
}

function isoDateOffset(daysAgo: number): string {
  const d = new Date()
  d.setUTCDate(d.getUTCDate() - daysAgo)
  return d.toISOString().slice(0, 10)
}

const HEATMAP_RANGE_DAYS: Record<'year' | 'half_year' | 'quarter', number> = {
  year: 364,
  half_year: 182,
  quarter: 90,
}

const HEATMAP_RADIUS_BY_SHAPE: Record<'rounded' | 'square' | 'circle', number> = {
  rounded: 3,
  square: 0,
  circle: 99,
}

const ZENKO_DASHBOARD_FAQ: FaqItem[] = [
  {
    id: 'rss',
    question: 'Why is Zenko memory (VmRSS) under 40 MB?',
    answer:
      'Zenko runs as a single statically compiled native Rust binary with mimalloc (no_thp), bounded Tokio worker threads, rustls, and SQLite WAL with bounded page cache — zero Node.js or Python runtimes.',
  },
  {
    id: 'vault',
    question: 'How does zenko_vault protect my API keys?',
    answer:
      'Every provider key and Telegram token is encrypted at rest in vault.enc with ChaCha20-Poly1305 and 0600 permissions. Only key slot names appear in telemetry — secret values are never exposed or logged.',
  },
  {
    id: 'kv-cache',
    question: 'What does KV Cache Hit measure?',
    answer:
      'It tracks the share of prompt tokens served from provider prompt-caching across active turns, directly cutting latency and spend on long autonomous engineering sessions.',
  },
  {
    id: 'studio',
    question: 'Can I customize every chart, dock, and chat widget?',
    answer:
      'Yes — open Appearance Studio (or press ⌘.) to switch between Apache ECharts and Motion-Brew widgets, toggle Recap Card, Quota Gauges, FAQ, glass docks, context meters, and full 60/30/10 palettes.',
  },
]

function buildActivityGridSeries(points: readonly DailyActivityPoint[], days: number): number[] {
  const byDate = new Map(points.map((p) => [p.date, p.events + p.tool_calls]))
  const out: number[] = []
  for (let i = days - 1; i >= 0; i -= 1) {
    out.push(byDate.get(isoDateOffset(i)) ?? 0)
  }
  return out
}

function buildMixChartRanges(points: readonly DailyActivityPoint[]) {
  const byDate = new Map(points.map((p) => [p.date, p]))
  const makeRange = (id: string, label: string, days: number) => {
    const pts = Array.from({ length: days }, (_, idx) => {
      const iso = isoDateOffset(days - 1 - idx)
      const pt = byDate.get(iso)
      const totalK = pt ? Number((pt.tokens / 1000).toFixed(2)) : 0
      const cachedK = pt ? Number((pt.cache_read_tokens / 1000).toFixed(2)) : 0
      const uncachedK = Number(Math.max(0, totalK - cachedK).toFixed(2))
      const toolWeight = pt ? Number((pt.tool_calls * 0.5).toFixed(2)) : 0
      return {
        label: iso.slice(8),
        detail: iso,
        values: [cachedK, uncachedK, toolWeight],
      }
    })
    const half = Math.max(1, Math.floor(pts.length / 2))
    const prevSum = pts.slice(0, half).reduce((a, p) => a + p.values[0] + p.values[1], 0)
    const currSum = pts.slice(half).reduce((a, p) => a + p.values[0] + p.values[1], 0)
    const pctChange = prevSum > 0 ? ((currSum - prevSum) / prevSum) * 100 : currSum > 0 ? 100 : 0
    return {
      id,
      label,
      points: pts,
      change: Number(pctChange.toFixed(1)),
      caption: `vs previous ${half}d`,
    }
  }
  return [
    makeRange('7d', '7D', 7),
    makeRange('14d', '14D', 14),
    makeRange('30d', '30D', 30),
  ]
}

function buildHeatmapOption(
  points: readonly DailyActivityPoint[],
  palette: ZenkoChartPalette,
  shape: 'rounded' | 'square' | 'circle',
  rangeKey: 'year' | 'half_year' | 'quarter',
  compact = false,
): EChartsCoreOption {
  const daysBack = compact ? 112 : HEATMAP_RANGE_DAYS[rangeKey]
  const startDate = isoDateOffset(daysBack)
  const endDate = isoDateOffset(0)
  const byDate = new Map(points.map((p) => [p.date, p]))

  const data: Array<[string, number]> = []
  let maxScore = 1
  for (let i = daysBack; i >= 0; i -= 1) {
    const key = isoDateOffset(i)
    const pt = byDate.get(key)
    const score = pt ? pt.events + pt.tool_calls : 0
    if (score > maxScore) maxScore = score
    data.push([key, score])
  }

  const ramp = buildAccentHeatmapRamp(palette)
  const radius = HEATMAP_RADIUS_BY_SHAPE[shape]
  const cellSize = compact ? [11, 11] : rangeKey === 'year' ? ['auto', 13] : ['auto', 16]

  return {
    animationDuration: 360,
    tooltip: {
      position: 'top',
      backgroundColor: palette.card,
      borderColor: hexWithAlpha(palette.accent, 0.42),
      borderWidth: 1,
      textStyle: {
        color: palette.fg,
        fontFamily: palette.fontMono,
        fontSize: 11,
      },
      formatter: (params: any) => {
        const [date, val] = params.value as [string, number]
        const safeDate = escapeHtml(String(date ?? ''))
        const safeFg = escapeHtml(palette.fg)
        const safeMuted = escapeHtml(palette.muted)
        const pt = byDate.get(date)
        if (!pt || val === 0) {
          return `<div style="line-height:1.5"><b>${safeDate}</b><br/><span style="color:${safeMuted}">No recorded activity</span></div>`
        }
        return [
          `<div style="line-height:1.55">`,
          `<b style="color:${safeFg}">${safeDate}</b>`,
          `<br/>Events: <b>${pt.events}</b> · Tools: <b>${pt.tool_calls}</b>`,
          `<br/>Tokens: <b>${escapeHtml(formatCompactTokens(pt.tokens))}</b>`,
          pt.cache_read_tokens > 0
            ? ` (${escapeHtml(formatCompactTokens(pt.cache_read_tokens))} cached)`
            : '',
          pt.cost_usd > 0 ? `<br/>Spend: <b>$${pt.cost_usd.toFixed(4)}</b>` : '',
          `</div>`,
        ].join('')
      },
    },
    visualMap: {
      show: false,
      min: 0,
      max: maxScore,
      type: 'piecewise',
      pieces: [
        { min: 0, max: 0, color: ramp[0] },
        { min: 1, max: Math.max(2, Math.ceil(maxScore * 0.25)), color: ramp[1] },
        {
          min: Math.max(2, Math.ceil(maxScore * 0.25)) + 1,
          max: Math.max(4, Math.ceil(maxScore * 0.55)),
          color: ramp[2],
        },
        {
          min: Math.max(4, Math.ceil(maxScore * 0.55)) + 1,
          max: Math.max(6, Math.ceil(maxScore * 0.8)),
          color: ramp[3],
        },
        { min: Math.max(6, Math.ceil(maxScore * 0.8)) + 1, color: ramp[4] },
      ],
    },
    calendar: {
      top: compact ? 22 : 28,
      left: compact ? 24 : 34,
      right: 12,
      bottom: 6,
      range: [startDate, endDate],
      cellSize,
      splitLine: { show: false },
      itemStyle: {
        color: 'transparent',
        borderWidth: 3,
        borderColor: palette.bg,
      },
      yearLabel: { show: false },
      monthLabel: {
        color: palette.muted,
        fontFamily: palette.fontMono,
        fontSize: compact ? 9.5 : 10.5,
        margin: 8,
      },
      dayLabel: {
        firstDay: 1,
        nameMap: ['', 'Mon', '', 'Wed', '', 'Fri', ''],
        color: palette.muted,
        fontFamily: palette.fontMono,
        fontSize: compact ? 9 : 10,
      },
    },
    series: [
      {
        type: 'heatmap',
        coordinateSystem: 'calendar',
        data,
        itemStyle: {
          borderRadius: radius,
          borderColor: palette.bg,
          borderWidth: shape === 'circle' ? 2.5 : 2,
        },
        emphasis: {
          itemStyle: {
            borderColor: palette.fg,
            borderWidth: 1.2,
          },
        },
      },
    ],
  }
}

function buildTokenTrendOption(
  points: readonly DailyActivityPoint[],
  palette: ZenkoChartPalette,
  chartTheme: 'monochrome_accent' | 'soft_gradient' | 'crisp_outline',
): EChartsCoreOption {
  const recent = points.slice(-18)
  const labels = recent.map((p) => p.date.slice(5))
  const totalTok = recent.map((p) => p.tokens)
  const cachedTok = recent.map((p) => p.cache_read_tokens)
  const isOutline = chartTheme === 'crisp_outline'
  const isGradient = chartTheme === 'soft_gradient'

  return {
    animationDuration: 360,
    grid: { top: 24, left: 46, right: 16, bottom: 26 },
    tooltip: {
      trigger: 'axis',
      backgroundColor: palette.card,
      borderColor: hexWithAlpha(palette.accent, 0.4),
      borderWidth: 1,
      textStyle: { color: palette.fg, fontFamily: palette.fontMono, fontSize: 11 },
    },
    legend: {
      top: 0,
      right: 6,
      itemWidth: 10,
      itemHeight: 6,
      textStyle: { color: palette.muted, fontFamily: palette.fontMono, fontSize: 10.5 },
    },
    xAxis: {
      type: 'category',
      data: labels.length > 0 ? labels : ['Today'],
      axisLine: { lineStyle: { color: palette.border } },
      axisTick: { show: false },
      axisLabel: { color: palette.muted, fontFamily: palette.fontMono, fontSize: 10 },
    },
    yAxis: {
      type: 'value',
      splitLine: { lineStyle: { color: hexWithAlpha(palette.border, 0.5), type: 'dashed' } },
      axisLabel: {
        color: palette.muted,
        fontFamily: palette.fontMono,
        fontSize: 10,
        formatter: (v: number) => formatCompactTokens(v),
      },
    },
    series: [
      {
        name: 'Total Tokens',
        type: isOutline ? 'line' : 'bar',
        barMaxWidth: 16,
        smooth: true,
        showSymbol: isOutline,
        data: totalTok.length > 0 ? totalTok : [0],
        itemStyle: {
          color: hexWithAlpha(palette.fg, isOutline ? 0.85 : 0.24),
          borderRadius: [4, 4, 0, 0],
        },
        lineStyle: { width: 1.75, color: hexWithAlpha(palette.fg, 0.78) },
      },
      {
        name: 'KV Cached',
        type: 'line',
        smooth: true,
        showSymbol: false,
        data: cachedTok.length > 0 ? cachedTok : [0],
        lineStyle: { width: 2, color: palette.accent },
        itemStyle: { color: palette.accent },
        areaStyle: isOutline
          ? undefined
          : {
              color: isGradient
                ? {
                    type: 'linear',
                    x: 0,
                    y: 0,
                    x2: 0,
                    y2: 1,
                    colorStops: [
                      { offset: 0, color: hexWithAlpha(palette.accent, 0.34) },
                      { offset: 1, color: hexWithAlpha(palette.accent, 0.02) },
                    ],
                  }
                : hexWithAlpha(palette.accent, 0.14),
            },
      },
    ],
  }
}

function buildStorageShadeRamp(palette: ZenkoChartPalette): readonly string[] {
  return [
    palette.accent,
    hexWithAlpha(palette.accent, 0.68),
    hexWithAlpha(palette.fg, 0.68),
    hexWithAlpha(palette.fg, 0.46),
    hexWithAlpha(palette.fg, 0.3),
    hexWithAlpha(palette.muted, 0.55),
    hexWithAlpha(palette.muted, 0.35),
    hexWithAlpha(palette.border, 0.9),
  ]
}

function buildStorageDonutOption(
  storage: DashboardAnalytics['storage'],
  palette: ZenkoChartPalette,
  chartTheme: 'monochrome_accent' | 'soft_gradient' | 'crisp_outline',
): EChartsCoreOption {
  const sorted = [...storage].sort((a, b) => b.bytes - a.bytes)
  const nonEmpty = sorted.filter((s) => s.bytes > 0)
  const items = nonEmpty.length > 0 ? nonEmpty : sorted.slice(0, 4)
  const shades = buildStorageShadeRamp(palette)

  return {
    animationDuration: 360,
    tooltip: {
      trigger: 'item',
      backgroundColor: palette.card,
      borderColor: hexWithAlpha(palette.accent, 0.4),
      borderWidth: 1,
      textStyle: { color: palette.fg, fontFamily: palette.fontMono, fontSize: 11 },
      formatter: (p: any) =>
        `<b>${escapeHtml(String(p?.name ?? ''))}</b><br/>${escapeHtml(formatBytes(Number(p?.value || 0)))} (${escapeHtml(String(p?.percent ?? 0))}%)`,
    },
    series: [
      {
        name: 'Storage',
        type: 'pie',
        radius: ['62%', '86%'],
        center: ['50%', '50%'],
        padAngle: 3,
        itemStyle: {
          borderRadius: 6,
          borderColor: chartTheme === 'crisp_outline' ? palette.accent : palette.bg,
          borderWidth: chartTheme === 'crisp_outline' ? 1.5 : 2,
        },
        label: { show: false },
        data: items.map((s, idx) => ({
          name: s.label,
          value: Math.max(s.bytes, nonEmpty.length === 0 ? 1 : 0),
          itemStyle: {
            color: chartTheme === 'crisp_outline' ? 'transparent' : shades[idx % shades.length],
          },
        })),
      },
    ],
  }
}

function buildToolsBarOption(
  tools: DashboardAnalytics['top_tools'],
  palette: ZenkoChartPalette,
  chartTheme: 'monochrome_accent' | 'soft_gradient' | 'crisp_outline',
): EChartsCoreOption {
  const top = [...tools].slice(0, 8).reverse()
  const isOutline = chartTheme === 'crisp_outline'
  return {
    animationDuration: 360,
    grid: { top: 8, left: 108, right: 24, bottom: 20 },
    tooltip: {
      trigger: 'axis',
      axisPointer: { type: 'shadow' },
      backgroundColor: palette.card,
      borderColor: hexWithAlpha(palette.accent, 0.4),
      borderWidth: 1,
      textStyle: { color: palette.fg, fontFamily: palette.fontMono, fontSize: 11 },
    },
    xAxis: {
      type: 'value',
      splitLine: { lineStyle: { color: hexWithAlpha(palette.border, 0.45), type: 'dashed' } },
      axisLabel: { color: palette.muted, fontFamily: palette.fontMono, fontSize: 10 },
    },
    yAxis: {
      type: 'category',
      data: top.map((t) => t.name),
      axisLine: { show: false },
      axisTick: { show: false },
      axisLabel: { color: palette.fg, fontFamily: palette.fontMono, fontSize: 10.5 },
    },
    series: [
      {
        name: 'Calls',
        type: 'bar',
        barMaxWidth: 14,
        data: top.map((t, i) => ({
          value: t.calls,
          itemStyle: {
            color: isOutline
              ? 'transparent'
              : i === top.length - 1
                ? palette.accent
                : hexWithAlpha(palette.accent, 0.56),
            borderColor: palette.accent,
            borderWidth: isOutline ? 1.5 : 0,
            borderRadius: [0, 5, 5, 0],
          },
        })),
      },
    ],
  }
}

const PREVIEW_ACTIVITY_POINTS: DailyActivityPoint[] = Array.from({ length: 112 }, (_, idx) => {
  const date = isoDateOffset(111 - idx)
  const wave = ((idx * 17 + (idx % 7) * 5) % 19)
  const active = wave > 5
  return {
    date,
    events: active ? wave : 0,
    turns: active ? Math.max(1, Math.floor(wave / 3)) : 0,
    tool_calls: active ? Math.floor(wave / 2) : 0,
    tokens: active ? wave * 1850 : 0,
    cache_read_tokens: active ? wave * 1240 : 0,
    cost_usd: active ? wave * 0.0004 : 0,
  }
})

function buildToolLatencyReliabilityOption(
  tools: DashboardAnalytics['top_tools'],
  palette: ZenkoChartPalette,
  chartTheme: 'monochrome_accent' | 'soft_gradient' | 'crisp_outline',
): EChartsCoreOption {
  const rows = [...tools].slice(0, 8).reverse()
  const isOutline = chartTheme === 'crisp_outline'
  const isGradient = chartTheme === 'soft_gradient'
  return {
    animationDuration: 360,
    grid: { top: 26, left: 112, right: 56, bottom: 22 },
    tooltip: {
      trigger: 'axis',
      axisPointer: { type: 'shadow' },
      backgroundColor: palette.card,
      borderColor: hexWithAlpha(palette.accent, 0.4),
      borderWidth: 1,
      textStyle: { color: palette.fg, fontFamily: palette.fontMono, fontSize: 11 },
      formatter: (params: any) => {
        const idx = params?.[0]?.dataIndex ?? 0
        const t = rows[idx]
        if (!t) return ''
        const okRate = t.calls > 0 ? (((t.calls - t.errors) / t.calls) * 100).toFixed(1) : '100.0'
        return [
          `<b>${escapeHtml(t.name)}</b>`,
          `Avg Latency: <b>${t.avg_duration_ms}ms</b>`,
          `Reliability: <b>${okRate}%</b> (${t.calls} calls · ${t.errors} err)`,
        ].join('<br/>')
      },
    },
    xAxis: [
      {
        type: 'value',
        name: 'ms',
        nameTextStyle: { color: palette.muted, fontFamily: palette.fontMono, fontSize: 9.5 },
        splitLine: { lineStyle: { color: hexWithAlpha(palette.border, 0.45), type: 'dashed' } },
        axisLabel: {
          color: palette.muted,
          fontFamily: palette.fontMono,
          fontSize: 10,
          formatter: (v: number) => `${v}ms`,
        },
      },
      {
        type: 'value',
        min: 0,
        max: 100,
        position: 'top',
        splitLine: { show: false },
        axisLabel: {
          color: palette.muted,
          fontFamily: palette.fontMono,
          fontSize: 9.5,
          formatter: (v: number) => `${v}%`,
        },
      },
    ],
    yAxis: {
      type: 'category',
      data: rows.map((t) => t.name),
      axisLine: { show: false },
      axisTick: { show: false },
      axisLabel: { color: palette.fg, fontFamily: palette.fontMono, fontSize: 10.5 },
    },
    series: [
      {
        name: 'Avg Latency (ms)',
        type: 'bar',
        xAxisIndex: 0,
        barMaxWidth: 14,
        data: rows.map((t) => {
          const hasErr = t.errors > 0
          return {
            value: t.avg_duration_ms,
            itemStyle: {
              color: isOutline
                ? 'transparent'
                : isGradient
                  ? {
                      type: 'linear',
                      x: 0,
                      y: 0,
                      x2: 1,
                      y2: 0,
                      colorStops: [
                        { offset: 0, color: hexWithAlpha(palette.accent, hasErr ? 0.35 : 0.25) },
                        { offset: 1, color: hasErr ? palette.accent : hexWithAlpha(palette.accent, 0.85) },
                      ],
                    }
                  : hasErr
                    ? palette.accent
                    : hexWithAlpha(palette.accent, 0.68),
              borderColor: palette.accent,
              borderWidth: isOutline ? 1.5 : 0,
              borderRadius: [0, 5, 5, 0],
            },
          }
        }),
        label: {
          show: true,
          position: 'right',
          color: palette.muted,
          fontFamily: palette.fontMono,
          fontSize: 9.5,
          formatter: (p: any) => {
            const t = rows[p.dataIndex]
            if (!t) return ''
            const ok = t.calls > 0 ? Math.round(((t.calls - t.errors) / t.calls) * 100) : 100
            return `${t.avg_duration_ms}ms · ${ok}%`
          },
        },
      },
      {
        name: 'Success %',
        type: 'scatter',
        xAxisIndex: 1,
        symbolSize: 7,
        data: rows.map((t) => (t.calls > 0 ? Math.round(((t.calls - t.errors) / t.calls) * 100) : 100)),
        itemStyle: {
          color: palette.fg,
          borderColor: palette.bg,
          borderWidth: 1.5,
        },
      },
    ],
  }
}

function buildModelUsageSpendOption(
  models: DashboardAnalytics['top_models'],
  palette: ZenkoChartPalette,
  chartTheme: 'monochrome_accent' | 'soft_gradient' | 'crisp_outline',
): EChartsCoreOption {
  const rows = [...models].slice(0, 6).reverse()
  const isOutline = chartTheme === 'crisp_outline'
  const shortName = (m: string) => (m.includes('/') ? m.split('/').pop() || m : m)
  return {
    animationDuration: 360,
    grid: { top: 24, left: 122, right: 64, bottom: 22 },
    legend: {
      top: 0,
      right: 0,
      itemWidth: 10,
      itemHeight: 6,
      textStyle: { color: palette.muted, fontFamily: palette.fontMono, fontSize: 10 },
    },
    tooltip: {
      trigger: 'axis',
      axisPointer: { type: 'shadow' },
      backgroundColor: palette.card,
      borderColor: hexWithAlpha(palette.accent, 0.4),
      borderWidth: 1,
      textStyle: { color: palette.fg, fontFamily: palette.fontMono, fontSize: 11 },
      formatter: (params: any) => {
        const idx = params?.[0]?.dataIndex ?? 0
        const m = rows[idx]
        if (!m) return ''
        const hit = m.tokens > 0 ? Math.round((m.cache_read_tokens / m.tokens) * 100) : 0
        return [
          `<b>${escapeHtml(shortName(m.model))}</b>`,
          `Calls: <b>${m.calls}</b> · Tokens: <b>${formatCompactTokens(m.tokens)}</b>`,
          `KV Cache Hit: <b>${hit}%</b> (${formatCompactTokens(m.cache_read_tokens)})`,
          `Spend: <b>$${m.cost_usd.toFixed(4)}</b>`,
        ].join('<br/>')
      },
    },
    xAxis: {
      type: 'value',
      splitLine: { lineStyle: { color: hexWithAlpha(palette.border, 0.45), type: 'dashed' } },
      axisLabel: {
        color: palette.muted,
        fontFamily: palette.fontMono,
        fontSize: 10,
        formatter: (v: number) => formatCompactTokens(v),
      },
    },
    yAxis: {
      type: 'category',
      data: rows.map((m) => shortName(m.model)),
      axisLine: { show: false },
      axisTick: { show: false },
      axisLabel: { color: palette.fg, fontFamily: palette.fontMono, fontSize: 10.5 },
    },
    series: [
      {
        name: 'KV Cached',
        type: 'bar',
        stack: 'tokens',
        barMaxWidth: 15,
        data: rows.map((m) => m.cache_read_tokens),
        itemStyle: {
          color: isOutline ? 'transparent' : palette.accent,
          borderColor: palette.accent,
          borderWidth: isOutline ? 1.5 : 0,
          borderRadius: [3, 0, 0, 3],
        },
      },
      {
        name: 'Uncached',
        type: 'bar',
        stack: 'tokens',
        barMaxWidth: 15,
        data: rows.map((m) => Math.max(0, m.tokens - m.cache_read_tokens)),
        itemStyle: {
          color: isOutline ? 'transparent' : hexWithAlpha(palette.fg, 0.24),
          borderColor: hexWithAlpha(palette.fg, 0.55),
          borderWidth: isOutline ? 1.2 : 0,
          borderRadius: [0, 4, 4, 0],
        },
        label: {
          show: true,
          position: 'right',
          color: palette.muted,
          fontFamily: palette.fontMono,
          fontSize: 10,
          formatter: (p: any) => {
            const m = rows[p.dataIndex]
            return m ? `$${m.cost_usd.toFixed(3)}` : ''
          },
        },
      },
    ],
  }
}

const PREVIEW_TOOLS_SAMPLE: DashboardAnalytics['top_tools'] = [
  { name: 'read_file', calls: 42, errors: 0, avg_duration_ms: 9 },
  { name: 'code_search', calls: 28, errors: 0, avg_duration_ms: 24 },
  { name: 'apply_patch', calls: 16, errors: 1, avg_duration_ms: 48 },
  { name: 'shell_exec', calls: 12, errors: 0, avg_duration_ms: 185 },
]

const PREVIEW_MODELS_SAMPLE: DashboardAnalytics['top_models'] = [
  { provider: 'minimax', model: 'minimax/MiniMax-M3.1-Flash', calls: 34, tokens: 124000, cache_read_tokens: 102000, cost_usd: 0.084 },
  { provider: 'openrouter', model: 'openrouter/claude-sonnet-4.5', calls: 12, tokens: 68000, cache_read_tokens: 51000, cost_usd: 0.214 },
  { provider: 'minimax', model: 'minimax/MiniMax-M2.7', calls: 8, tokens: 41000, cache_read_tokens: 33000, cost_usd: 0.036 },
]

/** Focused animated Live Preview used inside Theme Studio -> Dashboard. */
export function DashboardMiniPreview({
  ui,
  section = 'all',
}: {
  ui: UiCustomization
  section?: 'all' | 'layout' | 'charts' | 'heatmap' | 'modules'
}) {
  const dash = ui.components.dashboard || {
    layout: 'bento_grid' as const,
    chart_theme: 'monochrome_accent' as const,
    heatmap_shape: 'rounded' as const,
    heatmap_range: 'year' as const,
    widget_kit: 'echarts' as const,
    show_heatmap: true,
    show_storage_vault: true,
    show_token_trends: true,
    show_tools_table: true,
    show_subagents_jobs: true,
    show_logs: true,
    show_recap_card: false,
    show_quota_gauges: false,
    show_faq: false,
  }
  const widgetKit = dash.widget_kit || 'echarts'
  const recapStyle = dash.recap_style || 'motion_brew_recap'
  const showRecap = dash.show_recap_card ?? widgetKit !== 'echarts'
  const showQuota = dash.show_quota_gauges ?? widgetKit !== 'echarts'
  const showUsageMeter = dash.show_usage_meter !== false
  const showApiKeys = dash.show_api_keys !== false
  const showFaq = dash.show_faq ?? false

  const palette = useMemo(
    () => readZenkoChartPalette(),
    [ui.colors, ui.mode, ui.typography],
  )
  const heatmapOpt = useMemo(
    () =>
      buildHeatmapOption(
        PREVIEW_ACTIVITY_POINTS,
        palette,
        dash.heatmap_shape,
        dash.heatmap_range,
        true,
      ),
    [palette, dash.heatmap_shape, dash.heatmap_range],
  )
  const previewGrid = useMemo(
    () => buildActivityGridSeries(PREVIEW_ACTIVITY_POINTS, 98),
    [],
  )
  const previewLatencyOpt = useMemo(
    () => buildToolLatencyReliabilityOption(PREVIEW_TOOLS_SAMPLE, palette, dash.chart_theme),
    [palette, dash.chart_theme],
  )
  const previewModelOpt = useMemo(
    () => buildModelUsageSpendOption(PREVIEW_MODELS_SAMPLE, palette, dash.chart_theme),
    [palette, dash.chart_theme],
  )
  const ramp = buildAccentHeatmapRamp(palette)

  const showSectionLayout = section === 'all' || section === 'layout'
  const showSectionHeatmap = section === 'all' || section === 'heatmap'
  const showSectionCharts = section === 'all' || section === 'charts'
  const showSectionModules = section === 'all' || section === 'modules'

  return (
    <div className="flex w-full max-w-[660px] flex-col gap-3">
      {showSectionLayout && (
        <div
          className={cn(
            'grid gap-2',
            dash.layout === 'editorial_stack'
              ? 'grid-cols-2'
              : dash.layout === 'compact_ops'
                ? 'grid-cols-4'
                : 'grid-cols-3',
          )}
        >
          {[
            ['VmRSS', '28.4 MB'],
            ['Storage', '4.2 MB'],
            ['zenko_vault', '3 keys'],
            ...(dash.layout === 'compact_ops' ? [['Cache Hit', '82.1%']] : []),
          ].map(([k, v]) => (
            <div key={k} className="z-surface-card flex flex-col gap-0.5 !p-2.5">
              <span className="font-mono text-[9.5px] uppercase text-[var(--muted)]">{k}</span>
              <span className="font-mono text-[14px] font-semibold text-[var(--fg)]">{v}</span>
            </div>
          ))}
        </div>
      )}

      {showSectionHeatmap &&
        dash.show_heatmap &&
        (widgetKit === 'motion_brew' ? (
          <ActivityGrid
            title="Zenko Activity Contribution"
            data={previewGrid}
            unit="events"
            cellSize={10}
            cellShape={dash.heatmap_shape}
            colors={[ramp[1], ramp[2], ramp[3], ramp[4]]}
            className="zenko-mb-card w-full"
          />
        ) : (
          <div className="z-surface-card flex flex-col gap-1.5 !p-3">
            <div className="flex items-center justify-between text-[11px]">
              <span className="font-medium text-[var(--fg)]">Zenko Activity Contribution</span>
              <div className="flex items-center gap-1 font-mono text-[9.5px] text-[var(--muted)]">
                <span>Less</span>
                {ramp.map((c, i) => (
                  <span
                    key={i}
                    className="inline-block h-2.5 w-2.5"
                    style={{
                      backgroundColor: c,
                      borderRadius:
                        dash.heatmap_shape === 'circle'
                          ? 99
                          : dash.heatmap_shape === 'square'
                            ? 0
                            : 2,
                    }}
                  />
                ))}
                <span>More</span>
              </div>
            </div>
            <ZenkoChart option={heatmapOpt} height={112} />
          </div>
        ))}

      {showSectionHeatmap && !dash.show_heatmap && (
        <div className="rounded-xl border border-dashed border-[var(--border)] px-4 py-5 text-center font-mono text-[11.5px] text-[var(--muted)]">
          Activity heatmap is hidden on Dashboard.
        </div>
      )}

      {showSectionCharts && (
        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <div className="z-surface-card flex flex-col gap-1.5 !p-3">
            <span className="text-[11.5px] font-semibold text-[var(--fg)]">
              Tool Latency &amp; Reliability
            </span>
            <ZenkoChart option={previewLatencyOpt} height={150} />
          </div>
          <div className="z-surface-card flex flex-col gap-1.5 !p-3">
            <span className="text-[11.5px] font-semibold text-[var(--fg)]">
              Model Usage &amp; Spend
            </span>
            <ZenkoChart option={previewModelOpt} height={150} />
          </div>
        </div>
      )}

      {showSectionLayout &&
        showRecap &&
        (recapStyle === 'aimran_marker_highlight' ? (
          <div className="z-surface-card !p-3.5">
            <MarkerHighlight
              size={13}
              mainColor="var(--accent)"
              secondaryColor="color-mix(in srgb, var(--accent) 65%, var(--fg))"
              segments={[
                { text: '28.4 MB VmRSS', mark: 1 },
                { text: ' with ' },
                { text: '82.1% KV cache reuse', mark: 2 },
                { text: ' across local SQLite WAL — ' },
                { text: 'zero Node.js runtime', mark: 3 },
                { text: '.' },
              ]}
            />
          </div>
        ) : recapStyle === 'aimran_stretchtext' ? (
          <div className="z-surface-card !p-3.5">
            <Stretchtext
              size={13}
              kicker="Interactive Telemetry"
              mainColor="var(--accent)"
              secondaryColor="color-mix(in srgb, var(--accent) 30%, var(--surface))"
              segments={[
                { kind: 'text', text: 'Zenko runs ' },
                { kind: 'expand', id: 'rss', trigger: 'at 28.4 MB', detail: ' (native Rust + mimalloc)' },
                { kind: 'text', text: ' with ' },
                { kind: 'expand', id: 'kv', trigger: '82% KV cache', detail: ' (prompt-prefix caching active)' },
                { kind: 'text', text: '.' },
              ]}
            />
          </div>
        ) : (
          <RecapCard
            title="Zenko runtime recap"
            period="Live"
            parts={[
              'Zenko processed ',
              { value: 142, suffix: 'k tokens', icon: 'words' as const },
              ' at ',
              { value: 28.4, decimals: 1, suffix: ' MB VmRSS', icon: 'sun' as const },
              ' with ',
              { value: 82.1, decimals: 1, suffix: '% KV cache reuse', icon: 'trend' as const },
              '.',
            ]}
            badges={[
              {
                label: 'Native Rust',
                icon: 'spark' as const,
                note: 'Zero Node.js runtime under 30 MB VmRSS.',
                progress: 1,
              },
              {
                label: 'KV Cache Saver',
                icon: 'trend' as const,
                note: '82.1% prompt cache reuse across turns.',
                progress: 0.82,
              },
            ]}
            className="zenko-mb-card w-full"
          />
        ))}

      {showSectionModules && showQuota && (
        <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
          <QuotaGauge
            value={82}
            goal={100}
            unit="% KV cache"
            color={palette.accent}
            captionTitle="82% prompt cache efficiency"
            captionSubtitle="Target 100% KV reuse"
            hoverTitle="18% uncached headroom"
            hoverSubtitle="Healthy prompt caching"
            className="zenko-mb-card w-full"
          />
          <UsageRing
            title="Runtime Budgets"
            accentColor={palette.accent}
            metrics={[
              { label: 'VmRSS', value: 28, goal: 64, unit: 'MB' },
              { label: 'KV Cache', value: 82, goal: 100, unit: '%' },
              { label: 'Skills', value: 6, goal: 8, unit: 'on' },
            ]}
            className="zenko-mb-card w-full"
          />
        </div>
      )}

      {showSectionCharts && (widgetKit === 'motion_brew' || widgetKit === 'hybrid') && dash.show_token_trends && (
        <MixChart
          title="Token Volume & KV-Cache Mix"
          series={[
            { key: 'cached', label: 'KV Cached', color: palette.accent },
            { key: 'uncached', label: 'Uncached', color: hexWithAlpha(palette.fg, 0.52) },
            { key: 'tools', label: 'Tool Load', color: hexWithAlpha(palette.accent, 0.45) },
          ]}
          ranges={buildMixChartRanges(PREVIEW_ACTIVITY_POINTS)}
          unit="k"
          decimals={1}
          className="zenko-mb-card w-full"
        />
      )}

      {showSectionModules && showFaq && (
        <div className="z-surface-card !p-3">
          <RareFaq
            items={ZENKO_DASHBOARD_FAQ.slice(0, 2)}
            defaultValue={ZENKO_DASHBOARD_FAQ[0].id}
            accent="var(--accent)"
            avatar={<ZenkoFoxLogo size={16} variant="fox" />}
          />
        </div>
      )}

      {showSectionModules && showUsageMeter && (
        <UiArcUsageMeter
          compact
          primaryValue="$0.42"
          primaryCaption="of $5.00 daily"
          primaryPct={8.4}
          segments={[
            { id: 'kv', label: 'KV Cache Reuse', valueLabel: '82.1%', pct: 82.1 },
            { id: 'rss', label: 'Memory VmRSS', valueLabel: '28.4 MB', pct: 44.4, hint: '64 MB cap' },
          ]}
        />
      )}

      {showSectionModules && showApiKeys && <BeuiApiKeysManager compact />}

      <div className="flex flex-wrap items-center gap-1.5 font-mono text-[10px] text-[var(--muted)]">
        <span>kit:{widgetKit}</span>
        <span>·</span>
        <span>layout:{dash.layout}</span>
        <span>·</span>
        <span>charts:{dash.chart_theme}</span>
        <span>·</span>
        <span>
          modules:
          {[
            dash.show_heatmap && 'heatmap',
            showRecap && 'recap',
            showQuota && 'gauges',
            dash.show_token_trends && 'trends',
            dash.show_storage_vault && 'vault',
            dash.show_tools_table && 'tools',
            dash.show_logs && 'logs',
            showFaq && 'faq',
          ]
            .filter(Boolean)
            .join(', ')}
        </span>
      </div>
    </div>
  )
}

export function DashboardView({
  ui,
  telemetry,
  dailySpendLimitUsd = 5,
  subagents = [],
  onOpenCustomizeDashboard,
  onBackToChat,
  onRefresh,
}: {
  ui: UiCustomization
  telemetry?: DaemonTelemetry
  dailySpendLimitUsd?: number
  logs?: LogEntry[]
  jobs?: BackgroundJob[]
  subagents?: SubagentRecord[]
  subagentRoles?: SubagentRoleDescriptor[]
  taskKinds?: TaskKindMeta[]
  logCategories?: LogCategoryMeta[]
  logCounts?: Record<string, number>
  logsDir?: string
  onOpenCustomizeDashboard?: () => void
  onBackToChat?: () => void
  onKillAgent?: (agentId: string) => void
  onMergeAgent?: (agentId: string) => void
  onDiscardAgent?: (agentId: string) => void
  onPruneWorktrees?: () => void
  onMessageAgent?: (agentId: string, message: string, interrupt: boolean) => Promise<void> | void
  onInspectAgent?: (agentId: string) => void
  onStopJob?: (jobId: string) => void
  onRestartJob?: (jobId: string) => void
  onDeleteJob?: (jobId: string) => void
  onPruneJobs?: (kind: string) => void
  onQueryLogs?: (params: {
    category: string
    level: string
    sessionId: string
    search: string
  }) => void
  onRefresh: () => void
}) {
  const [data, setData] = useState<DashboardAnalytics | null>(null)
  const [loading, setLoading] = useState(false)
  const [hoveredStoreId, setHoveredStoreId] = useState<string | null>(null)

  const dash = ui.components.dashboard || {
    layout: 'bento_grid' as const,
    chart_theme: 'monochrome_accent' as const,
    heatmap_shape: 'rounded' as const,
    heatmap_range: 'year' as const,
    widget_kit: 'echarts' as const,
    show_heatmap: true,
    show_storage_vault: true,
    show_token_trends: true,
    show_tools_table: true,
    show_subagents_jobs: true,
    show_logs: true,
    show_recap_card: false,
    show_quota_gauges: false,
    show_faq: false,
  }
  const widgetKit = dash.widget_kit || 'echarts'
  const recapStyle = dash.recap_style || 'motion_brew_recap'
  const showRecap = dash.show_recap_card ?? widgetKit !== 'echarts'
  const showQuota = dash.show_quota_gauges ?? widgetKit !== 'echarts'
  const showUsageMeter = dash.show_usage_meter !== false
  const showApiKeys = dash.show_api_keys !== false
  const showFaq = dash.show_faq ?? false

  const loadDashboard = useCallback(async () => {
    setLoading(true)
    try {
      const res = await api<DashboardAnalytics>('/api/dashboard')
      setData(res)
    } catch {
      /* ignore transient fetch errors */
    } finally {
      setLoading(false)
    }
  }, [])

  useEffect(() => {
    loadDashboard()
  }, [loadDashboard])

  const palette = useMemo(
    () => readZenkoChartPalette(),
    [ui.colors, ui.mode, ui.typography, ui.surface.card_style],
  )
  const ramp = useMemo(() => buildAccentHeatmapRamp(palette), [palette])

  const activeTelemetry = data?.telemetry ?? telemetry
  const rssMb = activeTelemetry ? (activeTelemetry.rss_bytes / (1024 * 1024)).toFixed(1) : '0.0'
  const totalStorage = data ? formatBytes(data.total_storage_bytes) : formatBytes(activeTelemetry?.db_size_bytes ?? 0)
  const vault = data?.vault

  const heatmapOption = useMemo(
    () =>
      buildHeatmapOption(
        data?.daily_activity || [],
        palette,
        dash.heatmap_shape,
        dash.heatmap_range,
      ),
    [data?.daily_activity, palette, dash.heatmap_shape, dash.heatmap_range],
  )

  const tokenTrendOption = useMemo(
    () => buildTokenTrendOption(data?.daily_activity || [], palette, dash.chart_theme),
    [data?.daily_activity, palette, dash.chart_theme],
  )

  const storageDonutOption = useMemo(
    () => buildStorageDonutOption(data?.storage || [], palette, dash.chart_theme),
    [data?.storage, palette, dash.chart_theme],
  )

  const toolsBarOption = useMemo(
    () => buildToolsBarOption(data?.top_tools || [], palette, dash.chart_theme),
    [data?.top_tools, palette, dash.chart_theme],
  )

  const toolLatencyOption = useMemo(
    () => buildToolLatencyReliabilityOption(data?.top_tools || [], palette, dash.chart_theme),
    [data?.top_tools, palette, dash.chart_theme],
  )

  const modelUsageSpendOption = useMemo(
    () => buildModelUsageSpendOption(data?.top_models || [], palette, dash.chart_theme),
    [data?.top_models, palette, dash.chart_theme],
  )

  const toolSummaryStats = useMemo(() => {
    const list = data?.top_tools || []
    const calls = list.reduce((a, t) => a + t.calls, 0)
    const errors = list.reduce((a, t) => a + t.errors, 0)
    const weightedMs = list.reduce((a, t) => a + t.avg_duration_ms * Math.max(1, t.calls), 0)
    const avgMs = calls > 0 ? Math.round(weightedMs / calls) : 0
    const reliabilityPct = calls > 0 ? ((calls - errors) / calls) * 100 : 100
    return { calls, errors, avgMs, reliabilityPct }
  }, [data?.top_tools])

  const modelSpendShares = useMemo(() => {
    const list = data?.top_models || []
    const totalCost = list.reduce((a, m) => a + m.cost_usd, 0)
    return list.slice(0, 6).map((m) => ({
      name: m.model.includes('/') ? m.model.split('/').pop() || m.model : m.model,
      calls: m.calls,
      tokens: m.tokens,
      cacheHitPct: m.tokens > 0 ? Math.round((m.cache_read_tokens / m.tokens) * 100) : 0,
      costUsd: m.cost_usd,
      sharePct: totalCost > 0 ? Math.max(4, (m.cost_usd / totalCost) * 100) : 100 / Math.max(1, list.length),
    }))
  }, [data?.top_models])

  const activityGridDays = HEATMAP_RANGE_DAYS[dash.heatmap_range] ?? 364
  const activityGridData = useMemo(
    () => buildActivityGridSeries(data?.daily_activity || [], activityGridDays),
    [data?.daily_activity, activityGridDays],
  )
  const mixRanges = useMemo(
    () => buildMixChartRanges(data?.daily_activity || []),
    [data?.daily_activity],
  )
  const mixSeries = useMemo(
    () => [
      { key: 'cached', label: 'KV Cached', color: palette.accent },
      { key: 'uncached', label: 'Uncached', color: hexWithAlpha(palette.fg, 0.52) },
      { key: 'tools', label: 'Tool Load', color: hexWithAlpha(palette.accent, 0.45) },
    ],
    [palette],
  )
  const recapPeriod = useMemo(
    () => new Date().toLocaleString('en-US', { month: 'long', year: 'numeric' }),
    [],
  )
  const recapParts = useMemo(
    () => [
      'Zenko processed ',
      { value: Math.round((data?.total_tokens ?? 0) / 1000), suffix: 'k tokens', icon: 'words' as const },
      ' across ',
      { value: data?.active_days ?? 0, suffix: ' active days', icon: 'sun' as const },
      ' with a ',
      { value: data?.streak_days ?? 0, suffix: '-day streak', icon: 'streak' as const },
      ' and ',
      {
        value: Number((activeTelemetry?.cache_hit_pct ?? 0).toFixed(1)),
        decimals: 1,
        suffix: '% KV cache hit',
        icon: 'trend' as const,
      },
      '.',
    ],
    [data?.total_tokens, data?.active_days, data?.streak_days, activeTelemetry?.cache_hit_pct],
  )
  const recapBadges = useMemo(
    () => [
      {
        label: 'Tool Mastery',
        icon: 'spark' as const,
        note: `${data?.counts.tool_calls ?? 0} tool invocations executed cleanly.`,
        progress: Math.min(1, (data?.counts.tool_calls ?? 0) / 100),
      },
      {
        label: 'KV Cache Saver',
        icon: 'trend' as const,
        note: `${formatCompactTokens(data?.total_cache_read_tokens ?? 0)} tokens served from cache.`,
        progress: Math.min(1, (activeTelemetry?.cache_hit_pct ?? 0) / 100),
      },
      {
        label: 'Vault Shield',
        icon: 'feather' as const,
        note: vault?.encrypted
          ? `${vault.key_count} encrypted secret slot(s) locked via ${vault.cipher}.`
          : 'Vault initialized and ready for credentials.',
        progress: vault?.encrypted ? 1 : 0.35,
      },
    ],
    [
      data?.counts.tool_calls,
      data?.total_cache_read_tokens,
      activeTelemetry?.cache_hit_pct,
      vault?.encrypted,
      vault?.key_count,
      vault?.cipher,
    ],
  )

  const storageBreakdown = useMemo(() => {
    const shades = buildStorageShadeRamp(palette)
    const sorted = [...(data?.storage || [])].sort((a, b) => b.bytes - a.bytes)
    const totalBytes = Math.max(1, data?.total_storage_bytes ?? sorted.reduce((a, s) => a + s.bytes, 0))
    const totalFiles = sorted.reduce((a, s) => a + s.files, 0)
    const rows = sorted.map((s, idx) => {
      const pct = (s.bytes / totalBytes) * 100
      return {
        id: s.id,
        label: s.label,
        bytes: s.bytes,
        size: formatBytes(s.bytes),
        files: s.files,
        pct,
        share: pct >= 0.1 || s.bytes === 0 ? `${pct.toFixed(1)}%` : '<0.1%',
        color: shades[idx % shades.length],
      }
    })
    return { rows, totalFiles, topStore: rows[0] ?? null }
  }, [data?.storage, data?.total_storage_bytes, palette])

  const gridTwoCol =
    dash.layout === 'editorial_stack'
      ? 'grid-cols-1'
      : 'grid-cols-1 lg:grid-cols-2'

  const kpiGrid =
    dash.layout === 'compact_ops'
      ? 'grid-cols-2 sm:grid-cols-3 lg:grid-cols-6'
      : dash.layout === 'editorial_stack'
        ? 'grid-cols-2 sm:grid-cols-3'
        : 'grid-cols-2 sm:grid-cols-3 lg:grid-cols-6'

  return (
    <CompactScrollArea
      smooth={ui.motion.smooth_scroll !== false}
      className="h-full min-h-0 w-full flex-1"
      viewportClassName="py-6 pl-5 pr-20 sm:pl-8 sm:pr-24 lg:pl-10 lg:pr-24"
    >
      <div
        data-fullscreen-page="dashboard"
        data-dock-clearance="right"
        className="mx-auto flex w-full max-w-[1680px] flex-col gap-6"
      >
        {/* Header */}
        <div className="flex flex-wrap items-end justify-between gap-3">
          <div>
            <div className="flex flex-wrap items-center gap-2.5">
              {onBackToChat && (
                <ZenkoTooltip label="Back to Chat" side="bottom">
                  <button
                    type="button"
                    onClick={onBackToChat}
                    className="inline-flex h-8 cursor-pointer items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--surface)]/80 px-2.5 text-[12px] font-medium text-[var(--muted)] transition-colors hover:border-[var(--accent)]/55 hover:text-[var(--fg)]"
                  >
                    <ArrowLeft size={13} />
                    <span>Chat</span>
                  </button>
                </ZenkoTooltip>
              )}
              <h1
                className="text-[24px] font-semibold tracking-[-0.03em] text-[var(--fg)]"
                style={{ fontFamily: 'var(--font-display)' }}
              >
                Dashboard
              </h1>
              <span className="rounded-full border border-[var(--border)] bg-[var(--surface)] px-2.5 py-0.5 font-mono text-[10.5px] text-[var(--muted)]">
                PID {activeTelemetry?.pid ?? '—'} · up {formatUptime(activeTelemetry?.uptime_secs ?? 0)}
              </span>
              {activeTelemetry?.telegram_connected && (
                <span
                  className="rounded-full border px-2.5 py-0.5 font-mono text-[10.5px]"
                  style={{
                    color: 'var(--accent)',
                    borderColor: 'color-mix(in srgb, var(--accent) 40%, var(--border))',
                    backgroundColor: 'color-mix(in srgb, var(--accent) 8%, transparent)',
                  }}
                >
                  @{activeTelemetry.telegram_bot_username || 'telegram'}
                </span>
              )}
            </div>
            <p className="mt-1 text-[13px] text-[var(--muted)]">
              Live Zenko usage heatmap, token &amp; KV-cache telemetry, visual tool/model analytics, storage footprint, and encrypted vault manager.
            </p>
          </div>
          <div className="flex items-center gap-2">
            {onOpenCustomizeDashboard && (
              <ZenkoTooltip label="Customize Dashboard charts & modules" side="bottom">
                <button
                  type="button"
                  onClick={onOpenCustomizeDashboard}
                  className="z-btn z-btn-ghost z-btn-sm"
                >
                  <Palette size={13} /> Customize
                </button>
              </ZenkoTooltip>
            )}
            <ZenkoTooltip label="Refresh live telemetry & analytics" side="bottom">
              <button
                type="button"
                onClick={() => {
                  loadDashboard()
                  onRefresh()
                }}
                className="z-btn z-btn-secondary z-btn-sm"
              >
                <RefreshCw size={13} className={loading ? 'animate-spin' : ''} /> Refresh
              </button>
            </ZenkoTooltip>
          </div>
        </div>

        {/* 6-KPI Live Strip */}
        <div className={cn('grid gap-3', kpiGrid)}>
          {[
            {
              label: 'Memory (VmRSS)',
              val: `${rssMb} MB`,
              sub: `${activeTelemetry?.active_jobs ?? 0} active jobs`,
              icon: Cpu,
            },
            {
              label: 'Total Storage',
              val: totalStorage,
              sub: `${data?.storage.reduce((a, b) => a + b.files, 0) ?? 0} files tracked`,
              icon: Activity,
            },
            {
              label: 'zenko_vault',
              val: vault ? `${vault.key_count} ${vault.key_count === 1 ? 'key' : 'keys'}` : '—',
              sub: vault?.encrypted ? 'ChaCha20 locked' : 'No secrets yet',
              icon: ShieldCheck,
            },
            {
              label: 'KV Cache Hit',
              val: `${(activeTelemetry?.cache_hit_pct ?? 0).toFixed(1)}%`,
              sub: `${formatCompactTokens(data?.total_cache_read_tokens ?? 0)} cached`,
              icon: Zap,
            },
            {
              label: 'Spend Ledger',
              val: `$${(activeTelemetry?.daily_cost_usd ?? 0).toFixed(4)}`,
              sub: `Total $${(activeTelemetry?.total_cost_usd ?? 0).toFixed(4)}`,
              icon: Terminal,
            },
            {
              label: 'Activity Streak',
              val: `${data?.streak_days ?? 0}d`,
              sub: `${data?.counts.sessions ?? 0} sessions · ${data?.counts.tool_calls ?? 0} tools`,
              icon: KeyRound,
            },
          ].map((kpi) => {
            const Icon = kpi.icon
            return (
              <div key={kpi.label} className="z-surface-card flex flex-col gap-1.5">
                <div className="flex items-center justify-between text-[var(--muted)]">
                  <span className="font-mono text-[10.5px] uppercase tracking-wider">
                    {kpi.label}
                  </span>
                  <Icon size={13} className="opacity-70" />
                </div>
                <span className="font-mono text-[20px] font-semibold tracking-tight text-[var(--fg)]">
                  {kpi.val}
                </span>
                <span className="truncate font-mono text-[10.5px] text-[var(--muted)]">
                  {kpi.sub}
                </span>
              </div>
            )
          })}
        </div>

        {/* 0. Narrative Recap (Motion-Brew RecapCard | AIMRAN MarkerHighlight | AIMRAN Stretchtext) */}
        {showRecap &&
          (recapStyle === 'aimran_marker_highlight' ? (
            <div className="z-surface-card flex flex-col gap-2">
              <div className="flex items-center justify-between">
                <span className="font-mono text-[10.5px] uppercase tracking-wider text-[var(--muted)]">
                  Zenko Runtime Recap · {recapPeriod}
                </span>
                {onOpenCustomizeDashboard && (
                  <button
                    type="button"
                    onClick={onOpenCustomizeDashboard}
                    className="cursor-pointer font-mono text-[10.5px] text-[var(--accent)] hover:underline"
                  >
                    Customize
                  </button>
                )}
              </div>
              <MarkerHighlight
                size={15}
                mainColor="var(--accent)"
                secondaryColor="color-mix(in srgb, var(--accent) 65%, var(--fg))"
                segments={[
                  {
                    text: `${formatCompactTokens(data?.total_tokens ?? 0)} tokens processed`,
                    mark: 1,
                  },
                  {
                    text: ` across ${data?.active_days ?? 0} active days with `,
                  },
                  {
                    text: `${(activeTelemetry?.cache_hit_pct ?? 0).toFixed(1)}% KV cache hit`,
                    mark: 2,
                  },
                  {
                    text: ` and ${data?.counts.tool_calls ?? 0} tool runs inside `,
                  },
                  {
                    text: `${rssMb} MB native Rust VmRSS`,
                    mark: 3,
                  },
                  { text: '.' },
                ]}
              />
            </div>
          ) : recapStyle === 'aimran_stretchtext' ? (
            <div className="z-surface-card flex flex-col gap-2">
              <Stretchtext
                size={15}
                kicker={`Zenko Runtime Recap · ${recapPeriod}`}
                mainColor="var(--accent)"
                secondaryColor="color-mix(in srgb, var(--accent) 30%, var(--surface))"
                segments={[
                  { kind: 'text', text: 'Zenko processed ' },
                  {
                    kind: 'expand',
                    id: 'tokens',
                    trigger: `${formatCompactTokens(data?.total_tokens ?? 0)} tokens`,
                    detail: ` (${formatCompactTokens(data?.total_cache_read_tokens ?? 0)} served from prompt cache)`,
                  },
                  { kind: 'text', text: ' over ' },
                  {
                    kind: 'expand',
                    id: 'days',
                    trigger: `${data?.active_days ?? 0} active days`,
                    detail: ` (${data?.streak_days ?? 0}-day streak across ${data?.counts.sessions ?? 0} sessions)`,
                  },
                  { kind: 'text', text: ' while staying ' },
                  {
                    kind: 'expand',
                    id: 'rss',
                    trigger: `lightweight at ${rssMb} MB`,
                    detail: ` (SQLite WAL ${totalStorage}, ${vault?.key_count ?? 0} encrypted vault keys)`,
                  },
                  { kind: 'text', text: '.' },
                ]}
              />
            </div>
          ) : (
            <RecapCard
              title="Zenko runtime recap"
              period={recapPeriod}
              parts={recapParts}
              badges={recapBadges}
              actionLabel={onOpenCustomizeDashboard ? 'Customize dashboard' : null}
              onAction={onOpenCustomizeDashboard}
              className="zenko-mb-card w-full"
            />
          ))}

        {showQuota && (
          <div className={cn('grid gap-5', gridTwoCol)}>
            <QuotaGauge
              value={Math.round(activeTelemetry?.cache_hit_pct ?? 0)}
              goal={100}
              unit="% KV cache"
              color={palette.accent}
              captionTitle={`${Math.round(activeTelemetry?.cache_hit_pct ?? 0)}% prompt cache efficiency`}
              captionSubtitle={`${formatCompactTokens(data?.total_cache_read_tokens ?? 0)} tokens served from cache`}
              hoverTitle={`${Math.max(0, 100 - Math.round(activeTelemetry?.cache_hit_pct ?? 0))}% uncached share`}
              hoverSubtitle="Live KV prompt reuse ratio"
              className="zenko-mb-card w-full"
            />
            <UsageRing
              title="Runtime Budgets"
              accentColor={palette.accent}
              metrics={[
                { label: 'VmRSS', value: Number(rssMb) || 0, goal: 64, unit: 'MB' },
                {
                  label: 'KV Cache',
                  value: Math.round(activeTelemetry?.cache_hit_pct ?? 0),
                  goal: 100,
                  unit: '%',
                },
                {
                  label: 'Skills',
                  value: data?.counts.skills_enabled ?? 0,
                  goal: Math.max(1, data?.counts.skills_total ?? 1),
                  unit: 'on',
                },
              ]}
              className="zenko-mb-card w-full"
            />
          </div>
        )}

        {/* 1. GitHub-Style Zenko Usage Activity Contribution Heatmap (ECharts | Motion-Brew | Hybrid) */}
        {dash.show_heatmap && (
          <div className="flex flex-col gap-4">
            {widgetKit !== 'motion_brew' && (
              <div className="z-surface-card flex flex-col gap-3">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div>
                    <h2 className="text-[14px] font-semibold text-[var(--fg)]">
                      Zenko Activity Contribution
                    </h2>
                    <p className="font-mono text-[11px] text-[var(--muted)]">
                      {data?.active_days ?? 0} active days · {data?.streak_days ?? 0}-day streak ·{' '}
                      {formatCompactTokens(data?.total_tokens ?? 0)} total tokens ·{' '}
                      {data?.counts.tool_calls ?? 0} tool runs
                    </p>
                  </div>
                  <div className="flex items-center gap-1.5 font-mono text-[10.5px] text-[var(--muted)]">
                    <span>Less</span>
                    {ramp.map((c, idx) => (
                      <span
                        key={idx}
                        className="inline-block h-3 w-3"
                        style={{
                          backgroundColor: c,
                          borderRadius:
                            dash.heatmap_shape === 'circle'
                              ? 99
                              : dash.heatmap_shape === 'square'
                                ? 0
                                : 3,
                        }}
                      />
                    ))}
                    <span>More</span>
                  </div>
                </div>
                <ZenkoChart
                  option={heatmapOption}
                  height={dash.heatmap_range === 'year' ? 168 : 184}
                />
              </div>
            )}
            {(widgetKit === 'motion_brew' || widgetKit === 'hybrid') && (
              <ActivityGrid
                title="Zenko Activity Grid"
                data={activityGridData}
                unit="events"
                cellShape={dash.heatmap_shape}
                colors={[ramp[1], ramp[2], ramp[3], ramp[4]]}
                className="zenko-mb-card w-full"
              />
            )}
          </div>
        )}

        {/* 1b. UiArc Usage Meter & BeUI Pro API Keys Manager */}
        {(showUsageMeter || showApiKeys) && (
          <div className={cn('grid items-start gap-5', showUsageMeter && showApiKeys ? gridTwoCol : 'grid-cols-1')}>
            {showUsageMeter && (() => {
              const dailySpend = activeTelemetry?.daily_cost_usd ?? 0
              const spendCap = Math.max(0.01, dailySpendLimitUsd || 5)
              const spendPct = Math.min(100, (dailySpend / spendCap) * 100)
              const spendRemaining = Math.max(0, spendCap - dailySpend)
              const kvPct = Math.min(100, Math.max(0, activeTelemetry?.cache_hit_pct ?? 0))
              const rssVal = Number(rssMb) || 0
              const rssPct = Math.min(100, (rssVal / 64) * 100)
              const skillTotal = Math.max(1, data?.counts.skills_total ?? 1)
              const skillOn = data?.counts.skills_enabled ?? 0
              return (
                <UiArcUsageMeter
                  primaryValue={dailySpend > 0 ? `$${dailySpend.toFixed(4)}` : `${kvPct.toFixed(0)}%`}
                  primaryCaption={
                    dailySpend > 0
                      ? `of $${spendCap.toFixed(2)} daily cap`
                      : 'KV cache efficiency'
                  }
                  primaryPct={dailySpend > 0 ? spendPct : kvPct}
                  secondaryBadge={`KV ${kvPct.toFixed(0)}%`}
                  segments={[
                    {
                      id: 'spend',
                      label: 'Daily Spend Budget',
                      valueLabel: `$${dailySpend.toFixed(4)}`,
                      hint: `$${spendCap.toFixed(2)} cap`,
                      pct: spendPct,
                    },
                    {
                      id: 'kv_cache',
                      label: 'KV Cache Reuse',
                      valueLabel: `${kvPct.toFixed(1)}%`,
                      hint: `${formatCompactTokens(data?.total_cache_read_tokens ?? 0)} hit`,
                      pct: kvPct,
                    },
                    {
                      id: 'memory_rss',
                      label: 'Daemon Memory',
                      valueLabel: `${rssMb} MB`,
                      hint: '64 MB target',
                      pct: rssPct,
                    },
                    {
                      id: 'skills',
                      label: 'Active Skills',
                      valueLabel: `${skillOn}/${data?.counts.skills_total ?? 0}`,
                      hint: 'enabled',
                      pct: (skillOn / skillTotal) * 100,
                    },
                  ]}
                  summaryPills={[
                    { label: 'Budget Left', value: `$${spendRemaining.toFixed(2)}` },
                    { label: 'Uptime', value: formatUptime(activeTelemetry?.uptime_secs ?? 0) },
                    { label: 'Sessions', value: String(data?.counts.sessions ?? 0) },
                    { label: 'Tokens', value: formatCompactTokens(data?.total_tokens ?? 0) },
                  ]}
                />
              )
            })()}
            {showApiKeys && (
              <BeuiApiKeysManager
                onVaultChanged={() => {
                  loadDashboard()
                  onRefresh()
                }}
              />
            )}
          </div>
        )}

        {/* 2. Storage & zenko_vault Visual Inspector */}
        {dash.show_storage_vault && (
          <div className={cn('grid items-start gap-5', gridTwoCol)}>
            <div
              data-slot="storage-breakdown-cockpit"
              className="z-surface-card flex flex-col gap-3.5"
            >
              {/* Storage Header */}
              <div className="flex items-start justify-between gap-2">
                <div className="flex min-w-0 items-center gap-2.5">
                  <span
                    className="flex size-7 shrink-0 items-center justify-center rounded-[8px] border"
                    style={{
                      color: 'var(--accent)',
                      borderColor: 'color-mix(in srgb, var(--accent) 34%, var(--border))',
                      backgroundColor: 'color-mix(in srgb, var(--accent) 10%, var(--surface))',
                    }}
                  >
                    <Database size={14} />
                  </span>
                  <div className="min-w-0">
                    <h2 className="truncate text-[14px] font-semibold text-[var(--fg)]">
                      Storage Breakdown
                    </h2>
                    <p className="truncate font-mono text-[11px] text-[var(--muted)]">
                      Disk footprint across SQLite WAL, Vault, Logs, Artifacts &amp; Hub
                    </p>
                  </div>
                </div>
                <span
                  className="shrink-0 rounded-full border px-2.5 py-0.5 font-mono text-[10px] tabular-nums"
                  style={{
                    color: 'var(--accent)',
                    borderColor: 'color-mix(in srgb, var(--accent) 38%, var(--border))',
                    backgroundColor: 'color-mix(in srgb, var(--accent) 9%, transparent)',
                  }}
                >
                  {totalStorage} · {storageBreakdown.totalFiles} files
                </span>
              </div>

              {/* Proportional Segmented Disk Allocation Rail */}
              {storageBreakdown.rows.length > 0 && (
                <div
                  className="flex h-2 w-full overflow-hidden rounded-full bg-[var(--border)]/65 p-[1px]"
                  aria-label="Proportional storage allocation"
                >
                  {storageBreakdown.rows
                    .filter((r) => r.bytes > 0)
                    .map((row) => {
                      const dimmed = hoveredStoreId !== null && hoveredStoreId !== row.id
                      return (
                        <button
                          key={row.id}
                          type="button"
                          title={`${row.label}: ${row.size} (${row.share})`}
                          onMouseEnter={() => setHoveredStoreId(row.id)}
                          onMouseLeave={() => setHoveredStoreId(null)}
                          className="h-full cursor-pointer transition-opacity duration-150 first:rounded-l-full last:rounded-r-full"
                          style={{
                            width: `${Math.max(2, row.pct)}%`,
                            backgroundColor: row.color,
                            opacity: dimmed ? 0.28 : 0.95,
                          }}
                        />
                      )
                    })}
                </div>
              )}

              {/* Split Cockpit: Centered Ring Readout + Dense Sorted Store Rows */}
              {(() => {
                const activeStore =
                  storageBreakdown.rows.find((r) => r.id === hoveredStoreId) ?? null
                return (
                  <div className="grid grid-cols-1 items-center gap-3.5 sm:grid-cols-[152px_1fr]">
                    <div className="flex flex-col items-center justify-center gap-1.5">
                      <div className="relative h-[146px] w-[146px]">
                        <ZenkoChart option={storageDonutOption} height={146} />
                        <div className="pointer-events-none absolute inset-0 flex flex-col items-center justify-center px-3 text-center">
                          <span className="font-mono text-[15px] font-semibold tracking-tight tabular-nums text-[var(--fg)]">
                            {activeStore ? activeStore.size : totalStorage}
                          </span>
                          <span className="max-w-[92px] truncate font-mono text-[9.5px] text-[var(--muted)]">
                            {activeStore ? activeStore.share : `${storageBreakdown.rows.length} stores`}
                          </span>
                        </div>
                      </div>
                      {storageBreakdown.topStore ? (
                        <div className="flex max-w-[152px] items-center gap-1.5 rounded-full border border-[var(--border)]/70 bg-[var(--surface)]/55 px-2.5 py-0.5 font-mono text-[10px] text-[var(--muted)]">
                          <span className="truncate">{storageBreakdown.topStore.label}</span>
                          <span className="shrink-0 font-semibold tabular-nums text-[var(--fg)]">
                            {storageBreakdown.topStore.share}
                          </span>
                        </div>
                      ) : null}
                    </div>

                    <div className="divide-y divide-[var(--border)]/50 overflow-hidden rounded-[10px] border border-[var(--border)]/70 bg-[var(--surface)]/45">
                      {storageBreakdown.rows.map((row) => {
                        const isHovered = hoveredStoreId === row.id
                        return (
                          <div
                            key={row.id}
                            onMouseEnter={() => setHoveredStoreId(row.id)}
                            onMouseLeave={() => setHoveredStoreId(null)}
                            className={cn(
                              'flex flex-col gap-1 px-3 py-2 transition-colors',
                              isHovered && 'bg-[var(--card)]/75',
                            )}
                          >
                            <div className="flex items-center justify-between gap-2 font-mono text-[11px]">
                              <div className="flex min-w-0 items-center gap-2">
                                <span
                                  aria-hidden="true"
                                  className="size-2 shrink-0 rounded-full"
                                  style={{ backgroundColor: row.color }}
                                />
                                <span className="truncate font-sans text-[12px] font-medium text-[var(--fg)]/90">
                                  {row.label}
                                </span>
                                <span className="shrink-0 text-[9.5px] tabular-nums text-[var(--muted)]">
                                  {row.files}f
                                </span>
                              </div>
                              <div className="flex shrink-0 items-baseline gap-2 tabular-nums">
                                <span className="text-[11.5px] font-semibold text-[var(--fg)]">
                                  {row.size}
                                </span>
                                <span className="w-10 text-right text-[10px] text-[var(--muted)]">
                                  {row.share}
                                </span>
                              </div>
                            </div>
                            <div className="h-1 w-full overflow-hidden rounded-full bg-[var(--border)]/60">
                              <div
                                className="h-full rounded-full transition-all duration-200"
                                style={{
                                  width: `${row.bytes > 0 ? Math.max(2, row.pct) : 0}%`,
                                  backgroundColor: row.color,
                                }}
                              />
                            </div>
                          </div>
                        )
                      })}
                    </div>
                  </div>
                )
              })()}
            </div>

            <div
              data-slot="vault-security-inventory"
              className="z-surface-card flex flex-col gap-4"
            >
              {/* Vault Header */}
              <div className="flex items-start justify-between gap-2">
                <div className="flex min-w-0 items-center gap-2.5">
                  <span
                    className="flex size-7 shrink-0 items-center justify-center rounded-[8px] border"
                    style={{
                      color: 'var(--accent)',
                      borderColor: 'color-mix(in srgb, var(--accent) 34%, var(--border))',
                      backgroundColor: 'color-mix(in srgb, var(--accent) 10%, var(--surface))',
                    }}
                  >
                    <ShieldCheck size={15} />
                  </span>
                  <div className="min-w-0">
                    <h2 className="truncate text-[14px] font-semibold text-[var(--fg)]">
                      zenko_vault Security & Inventory
                    </h2>
                    <p className="truncate font-mono text-[11px] text-[var(--muted)]">
                      AEAD-sealed credentials, zero-leak redaction & workspace entity counts
                    </p>
                  </div>
                </div>
                <span
                  className="shrink-0 rounded-full border px-2.5 py-0.5 font-mono text-[10px]"
                  style={{
                    color: vault?.encrypted ? 'var(--accent)' : 'var(--muted)',
                    borderColor: vault?.encrypted
                      ? 'color-mix(in srgb, var(--accent) 40%, var(--border))'
                      : 'var(--border)',
                    backgroundColor: vault?.encrypted
                      ? 'color-mix(in srgb, var(--accent) 10%, transparent)'
                      : 'transparent',
                  }}
                >
                  {vault?.encrypted ? `${vault.cipher} · 0600` : 'Initialized'}
                </span>
              </div>

              {/* Security Posture KPI Trio */}
              <div className="grid grid-cols-3 gap-2.5 font-mono text-[11px]">
                <div className="z-card-item flex flex-col gap-1 p-2.5">
                  <div className="flex items-center justify-between text-[10px] text-[var(--muted)]">
                    <span>Stored Secrets</span>
                    <KeyRound size={11} style={{ color: 'var(--accent)' }} />
                  </div>
                  <div className="flex items-baseline gap-1.5">
                    <span className="text-[17px] font-semibold tabular-nums text-[var(--fg)]">
                      {vault?.key_count ?? 0}
                    </span>
                    <span className="text-[9.5px] text-[var(--muted)]">slots</span>
                  </div>
                </div>
                <div className="z-card-item flex flex-col gap-1 p-2.5">
                  <div className="flex items-center justify-between text-[10px] text-[var(--muted)]">
                    <span>Vault Footprint</span>
                    <Lock size={11} className="text-[var(--muted)]" />
                  </div>
                  <div className="flex items-baseline gap-1.5">
                    <span className="text-[17px] font-semibold tabular-nums text-[var(--fg)]">
                      {formatBytes(vault?.size_bytes ?? 0)}
                    </span>
                    <span className="text-[9.5px] text-[var(--muted)]">sealed</span>
                  </div>
                </div>
                <div className="z-card-item flex flex-col gap-1 p-2.5">
                  <div className="flex items-center justify-between text-[10px] text-[var(--muted)]">
                    <span>Redaction</span>
                    <span
                      aria-hidden="true"
                      className="size-1.5 rounded-full"
                      style={{ backgroundColor: 'var(--accent)' }}
                    />
                  </div>
                  <div className="flex items-baseline gap-1.5">
                    <span className="text-[15px] font-semibold text-[var(--fg)]">Enforced</span>
                    <span className="text-[9.5px] text-[var(--muted)]">stdout</span>
                  </div>
                </div>
              </div>

              {/* Structured Encrypted Key Slot Matrix */}
              <div className="flex flex-col gap-2">
                <div className="flex items-center justify-between font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
                  <span>Encrypted Key Slots (Values Never Exposed)</span>
                  <span className="tabular-nums">{vault?.key_names.length ?? 0} active</span>
                </div>
                {vault && vault.key_names.length > 0 ? (
                  <div className="grid grid-cols-1 gap-1.5">
                    {vault.key_names.map((name) => {
                      const category = classifyVaultSlot(name)
                      return (
                        <div
                          key={name}
                          className="flex items-center justify-between gap-2.5 rounded-[10px] border border-[var(--border)]/75 bg-[var(--surface)]/65 px-3 py-2 font-mono text-[11px]"
                        >
                          <div className="flex min-w-0 items-center gap-2">
                            <span
                              className="flex size-5 shrink-0 items-center justify-center rounded-md border"
                              style={{
                                color: 'var(--accent)',
                                borderColor: 'color-mix(in srgb, var(--accent) 30%, var(--border))',
                                backgroundColor: 'color-mix(in srgb, var(--accent) 10%, transparent)',
                              }}
                            >
                              <KeyRound size={10.5} />
                            </span>
                            <span className="truncate font-medium text-[var(--fg)]">{name}</span>
                          </div>
                          <div className="flex shrink-0 items-center gap-2">
                            <span className="hidden tracking-[0.18em] text-[10px] text-[var(--muted)]/60 sm:inline">
                              ••••••••
                            </span>
                            <span className="rounded-full border border-[var(--border)] bg-[var(--card)] px-2 py-0.5 text-[9.5px] text-[var(--muted)]">
                              {category}
                            </span>
                            <span
                              className="inline-flex items-center gap-1 rounded-full border px-1.5 py-0.5 text-[9.5px]"
                              style={{
                                color: 'var(--accent)',
                                borderColor: 'color-mix(in srgb, var(--accent) 32%, var(--border))',
                              }}
                            >
                              <Lock size={8.5} />
                              AEAD
                            </span>
                          </div>
                        </div>
                      )
                    })}
                  </div>
                ) : (
                  <div className="rounded-[10px] border border-dashed border-[var(--border)] bg-[var(--surface)]/40 px-3 py-3 font-mono text-[11px] text-[var(--muted)]">
                    No API keys or tokens stored in vault.enc yet.
                  </div>
                )}
              </div>

              {/* Workspace Asset Inventory Visual Cards */}
              {(() => {
                const invItems = [
                  { label: 'Memory', value: data?.counts.memories ?? 0, display: String(data?.counts.memories ?? 0), icon: Brain },
                  {
                    label: 'Skills',
                    value: data?.counts.skills_enabled ?? 0,
                    display: `${data?.counts.skills_enabled ?? 0}/${data?.counts.skills_total ?? 0}`,
                    icon: Sparkles,
                  },
                  { label: 'Cron', value: data?.counts.cron_jobs ?? 0, display: String(data?.counts.cron_jobs ?? 0), icon: Clock },
                  { label: 'Goals', value: data?.counts.goal_loops ?? 0, display: String(data?.counts.goal_loops ?? 0), icon: Compass },
                  { label: 'MCP', value: data?.counts.mcp_servers ?? 0, display: String(data?.counts.mcp_servers ?? 0), icon: Plug },
                  {
                    label: 'Checkpoints',
                    value: data?.counts.checkpoints ?? 0,
                    display: String(data?.counts.checkpoints ?? 0),
                    icon: Bookmark,
                  },
                ]
                const maxCount = Math.max(1, ...invItems.map((it) => it.value))
                return (
                  <div className="flex flex-col gap-2 border-t border-[var(--border)]/65 pt-3">
                    <span className="font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
                      Workspace Asset Inventory
                    </span>
                    <div className="grid grid-cols-2 gap-2 font-mono text-[11px] sm:grid-cols-3">
                      {invItems.map((item) => {
                        const ItemIcon = item.icon
                        const fillPct = item.value > 0 ? Math.max(14, Math.round((item.value / maxCount) * 100)) : 0
                        return (
                          <div
                            key={item.label}
                            className="flex flex-col gap-1.5 rounded-[9px] border border-[var(--border)]/65 bg-[var(--surface)]/55 px-2.5 py-2"
                          >
                            <div className="flex items-center justify-between gap-1.5">
                              <span className="inline-flex items-center gap-1.5 text-[10px] text-[var(--muted)]">
                                <ItemIcon
                                  size={11}
                                  style={{ color: item.value > 0 ? 'var(--accent)' : 'var(--muted)' }}
                                />
                                {item.label}
                              </span>
                              <span className="text-[12.5px] font-semibold tabular-nums text-[var(--fg)]">
                                {item.display}
                              </span>
                            </div>
                            <div className="h-1 w-full overflow-hidden rounded-full bg-[var(--border)]/70">
                              <div
                                className="h-full rounded-full transition-all duration-300"
                                style={{
                                  width: `${fillPct}%`,
                                  backgroundColor:
                                    item.value > 0
                                      ? 'color-mix(in srgb, var(--accent) 82%, var(--fg))'
                                      : 'transparent',
                                }}
                              />
                            </div>
                          </div>
                        )
                      })}
                    </div>
                  </div>
                )
              })()}
            </div>
          </div>
        )}

        {/* 3. Token & KV-Cache Trend + Top Tools Bar Chart */}
        {(dash.show_token_trends || dash.show_tools_table) && (
          <div className={cn('grid gap-5', gridTwoCol)}>
            {dash.show_token_trends &&
              (widgetKit === 'motion_brew' ? (
                <MixChart
                  title="Token Volume & KV-Cache Mix"
                  series={mixSeries}
                  ranges={mixRanges}
                  unit="k"
                  decimals={1}
                  className="zenko-mb-card w-full"
                />
              ) : (
                <div className="z-surface-card flex flex-col gap-2">
                  <div>
                    <h2 className="text-[14px] font-semibold text-[var(--fg)]">
                      Token Volume & KV-Cache Savings
                    </h2>
                    <p className="font-mono text-[11px] text-[var(--muted)]">
                      Daily total tokens vs prompt-cache hits across active turns
                    </p>
                  </div>
                  <ZenkoChart option={tokenTrendOption} height={210} />
                </div>
              ))}

            {dash.show_tools_table && (
              <div className="z-surface-card flex flex-col gap-2">
                <div>
                  <h2 className="text-[14px] font-semibold text-[var(--fg)]">
                    Top Tool Executions
                  </h2>
                  <p className="font-mono text-[11px] text-[var(--muted)]">
                    Most frequently invoked native & MCP tools ({data?.counts.tool_calls ?? 0} total)
                  </p>
                </div>
                {(data?.top_tools?.length ?? 0) > 0 ? (
                  <ZenkoChart option={toolsBarOption} height={210} />
                ) : (
                  <div className="flex h-[210px] items-center justify-center font-mono text-[11.5px] text-[var(--muted)]">
                    Run a chat turn with tools to populate tool analytics.
                  </div>
                )}
              </div>
            )}
          </div>
        )}

        {dash.show_token_trends && widgetKit === 'hybrid' && (
          <MixChart
            title="Interactive Token & Tool Mix"
            series={mixSeries}
            ranges={mixRanges}
            unit="k"
            decimals={1}
            className="zenko-mb-card w-full"
          />
        )}

        {/* 4. Visual Charts: Tool Latency & Reliability + Model Usage & Spend */}
        {dash.show_tools_table && ((data?.top_tools?.length ?? 0) > 0 || (data?.top_models?.length ?? 0) > 0) && (
          <div className={cn('grid gap-5', gridTwoCol)}>
            {(data?.top_tools?.length ?? 0) > 0 && (
              <div className="z-surface-card flex flex-col gap-3">
                <div className="flex flex-wrap items-start justify-between gap-2">
                  <div>
                    <h2 className="text-[14px] font-semibold text-[var(--fg)]">
                      Tool Latency &amp; Reliability
                    </h2>
                    <p className="font-mono text-[11px] text-[var(--muted)]">
                      Average execution latency (bars) &amp; success rate % (markers)
                    </p>
                  </div>
                  <div className="flex items-center gap-1.5 font-mono text-[10px]">
                    <span className="rounded-md border border-[var(--border)] bg-[var(--bg)]/70 px-2 py-0.5 text-[var(--fg)]">
                      {toolSummaryStats.avgMs}ms avg
                    </span>
                    <span
                      className="rounded-md border px-2 py-0.5"
                      style={{
                        color: 'var(--accent)',
                        borderColor: 'color-mix(in srgb, var(--accent) 42%, var(--border))',
                        backgroundColor: 'color-mix(in srgb, var(--accent) 10%, transparent)',
                      }}
                    >
                      {toolSummaryStats.reliabilityPct.toFixed(1)}% ok
                    </span>
                    {toolSummaryStats.errors > 0 && (
                      <span className="rounded-md border border-[var(--border)] bg-[var(--bg)]/70 px-2 py-0.5 text-[var(--muted)]">
                        {toolSummaryStats.errors} err
                      </span>
                    )}
                  </div>
                </div>
                <ZenkoChart option={toolLatencyOption} height={240} />
              </div>
            )}

            {(data?.top_models?.length ?? 0) > 0 && (
              <div className="z-surface-card flex flex-col gap-3">
                <div className="flex flex-wrap items-start justify-between gap-2">
                  <div>
                    <h2 className="text-[14px] font-semibold text-[var(--fg)]">
                      Model Usage &amp; Spend
                    </h2>
                    <p className="font-mono text-[11px] text-[var(--muted)]">
                      KV cached vs. uncached token footprint &amp; per-model spend
                    </p>
                  </div>
                  <span className="rounded-md border border-[var(--border)] bg-[var(--bg)]/70 px-2 py-0.5 font-mono text-[10.5px] text-[var(--fg)]">
                    ${modelSpendShares.reduce((a, m) => a + m.costUsd, 0).toFixed(4)} total
                  </span>
                </div>
                <ZenkoChart option={modelUsageSpendOption} height={210} />
                <div className="flex flex-col gap-1.5 border-t border-[var(--border)]/60 pt-2.5">
                  {modelSpendShares.map((m) => (
                    <div key={m.name} className="flex items-center gap-2.5 text-[11px]">
                      <span className="w-32 truncate font-mono text-[var(--fg)]/90">{m.name}</span>
                      <div className="h-1.5 flex-1 overflow-hidden rounded-full bg-[var(--border)]/70">
                        <div
                          className="h-full rounded-full transition-all duration-300"
                          style={{ width: `${m.sharePct}%`, backgroundColor: 'var(--accent)' }}
                        />
                      </div>
                      <span className="w-12 shrink-0 text-right font-mono text-[10px] text-[var(--muted)]">
                        {m.cacheHitPct}% KV
                      </span>
                      <span className="w-16 shrink-0 text-right font-mono text-[10.5px] tabular-nums text-[var(--fg)]">
                        ${m.costUsd.toFixed(4)}
                      </span>
                    </div>
                  ))}
                </div>
              </div>
            )}
          </div>
        )}

        {/* 5. Active Agent Roster (Subagents & Orchestrator) */}
        {(dash.show_subagents_jobs || subagents.length > 0) && (
          <div className="z-surface-card flex flex-col gap-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div>
                <h2 className="text-[14px] font-semibold text-[var(--fg)]">
                  Agent Roster ({subagents.length})
                </h2>
                <p className="font-mono text-[11px] text-[var(--muted)]">
                  Live delegated subagents, depth, models, and token usage
                </p>
              </div>
              {onOpenCustomizeDashboard && (
                <button
                  type="button"
                  onClick={onOpenCustomizeDashboard}
                  className="cursor-pointer font-mono text-[10.5px] text-[var(--accent)] hover:underline"
                >
                  Customize
                </button>
              )}
            </div>
            {(() => {
              const rosterStyle =
                ui.components.workspace_views?.agent_roster_style || 'uistacks_agent_roster'
              if (rosterStyle === 'chatcn_subagent') {
                return (
                  <div className="flex flex-col gap-2">
                    {subagents.length > 0 && (
                      <ChatCnHandoff
                        fromAgent="Zenko Lead"
                        toAgent={subagents[0].role}
                        reason={`${subagents.length} delegated subagent${subagents.length === 1 ? '' : 's'}`}
                      />
                    )}
                    <div className="grid gap-2 md:grid-cols-2">
                      {subagents.map((sa) => (
                        <ChatCnSubagent key={sa.id} agent={sa} />
                      ))}
                    </div>
                  </div>
                )
              }
              return <UiStacksAgentRoster subagents={subagents} style={rosterStyle} />
            })()}
          </div>
        )}

        {/* 6. Interactive Runtime FAQ (RareUI FAQ — opt-in via Theme Studio) */}
        {showFaq && (
          <div className="z-surface-card flex flex-col gap-3">
            <div>
              <h2 className="text-[14px] font-semibold text-[var(--fg)]">
                Zenko Architecture &amp; FAQ
              </h2>
              <p className="font-mono text-[11px] text-[var(--muted)]">
                Click any question to expand live runtime notes
              </p>
            </div>
            <RareFaq
              items={ZENKO_DASHBOARD_FAQ}
              defaultValue={ZENKO_DASHBOARD_FAQ[0].id}
              accent="var(--accent)"
              avatar={<ZenkoFoxLogo size={18} variant="fox" />}
            />
          </div>
        )}
      </div>
    </CompactScrollArea>
  )
}
