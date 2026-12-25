import { useEffect, useMemo, useRef, useState, type RefObject } from 'react'

/**
 * Pure Fenwick Tree (Binary Indexed Tree) for O(log N) variable-height list virtualization:
 * - `update(index, delta)`: O(log N) incremental height update
 * - `prefixSum(count)`: O(log N) cumulative pixel offset
 * - `lowerBound(targetPx)`: O(log N) binary-lifting lookup mapping `scrollTop` → item index
 */
export class FenwickTree {
  private readonly tree: Float64Array
  private readonly values: Float64Array
  readonly size: number

  constructor(size: number, defaultValue: number) {
    this.size = Math.max(0, size)
    this.tree = new Float64Array(this.size + 1)
    this.values = new Float64Array(this.size)
    if (defaultValue !== 0 && this.size > 0) {
      this.values.fill(defaultValue)
      // Linear O(N) Fenwick tree construction
      for (let i = 1; i <= this.size; i++) {
        this.tree[i] += defaultValue
        const parent = i + (i & -i)
        if (parent <= this.size) {
          this.tree[parent] += this.tree[i]
        }
      }
    }
  }

  set(index: number, nextValue: number): void {
    if (index < 0 || index >= this.size) return
    const delta = nextValue - this.values[index]
    if (Math.abs(delta) < 0.25) return
    this.values[index] = nextValue
    for (let i = index + 1; i <= this.size; i += i & -i) {
      this.tree[i] += delta
    }
  }

  get(index: number): number {
    return index >= 0 && index < this.size ? this.values[index] : 0
  }

  /** Sum of `values[0..count)` in O(log N). */
  prefixSum(count: number): number {
    let idx = Math.max(0, Math.min(this.size, count))
    let sum = 0
    while (idx > 0) {
      sum += this.tree[idx]
      idx -= idx & -idx
    }
    return sum
  }

  total(): number {
    return this.prefixSum(this.size)
  }

  /** Largest index `i` such that `prefixSum(i) <= target` in O(log N) via binary lifting. */
  lowerBound(target: number): number {
    if (target <= 0 || this.size === 0) return 0
    let idx = 0
    let acc = 0
    let bit = 1
    while ((bit << 1) <= this.size) bit <<= 1
    while (bit > 0) {
      const next = idx + bit
      if (next <= this.size && acc + this.tree[next] <= target) {
        acc += this.tree[next]
        idx = next
      }
      bit >>= 1
    }
    return Math.min(this.size - 1, idx)
  }
}

function findScrollParent(el: HTMLElement | null): HTMLElement | null {
  let cur = el?.parentElement ?? null
  while (cur) {
    const style = window.getComputedStyle(cur)
    if (
      style.overflowY === 'auto' ||
      style.overflowY === 'scroll' ||
      cur.hasAttribute('data-zenko-scroll-viewport')
    ) {
      return cur
    }
    cur = cur.parentElement
  }
  return null
}

export interface FenwickVirtualRange {
  enabled: boolean
  startIndex: number
  endIndex: number
  paddingTop: number
  paddingBottom: number
}

/**
 * Variable-height Fenwick-Tree virtual window hook that attaches cleanly to the nearest
 * scrollable ancestor (such as Zenko's `<CompactScrollArea>` viewport) with passive rAF
 * scroll tracking. Only activates above `threshold` items to keep short lists zero-overhead.
 */
export function useFenwickVirtualList(
  containerRef: RefObject<HTMLElement | null>,
  count: number,
  {
    estimatePx = 34,
    overscan = 10,
    threshold = 36,
  }: {
    estimatePx?: number
    overscan?: number
    threshold?: number
  } = {},
): FenwickVirtualRange {
  const enabled = count > threshold
  const tree = useMemo(
    () => (enabled ? new FenwickTree(count, estimatePx) : null),
    [enabled, count, estimatePx],
  )
  const [windowState, setWindowState] = useState<{ start: number; end: number }>({
    start: 0,
    end: Math.min(count, 40),
  })
  const rafRef = useRef(0)

  useEffect(() => {
    if (!enabled || !tree) return
    const container = containerRef.current
    if (!container) return
    const scroller = findScrollParent(container)
    if (!scroller) {
      setWindowState({ start: 0, end: count })
      return
    }

    const compute = () => {
      rafRef.current = 0
      const scrollerRect = scroller.getBoundingClientRect()
      const containerRect = container.getBoundingClientRect()
      const relTop = Math.max(0, scrollerRect.top - containerRect.top)
      const viewportH = scroller.clientHeight || 640
      const first = Math.max(0, tree.lowerBound(relTop) - overscan)
      const last = Math.min(count, tree.lowerBound(relTop + viewportH) + overscan + 2)
      setWindowState((prev) =>
        prev.start === first && prev.end === last ? prev : { start: first, end: last },
      )
    }

    const schedule = () => {
      if (!rafRef.current) {
        rafRef.current = window.requestAnimationFrame(compute)
      }
    }

    compute()
    scroller.addEventListener('scroll', schedule, { passive: true })
    const ro = typeof ResizeObserver !== 'undefined' ? new ResizeObserver(schedule) : null
    ro?.observe(scroller)

    return () => {
      scroller.removeEventListener('scroll', schedule)
      ro?.disconnect()
      if (rafRef.current) {
        window.cancelAnimationFrame(rafRef.current)
        rafRef.current = 0
      }
    }
  }, [containerRef, enabled, tree, count, overscan])

  if (!enabled || !tree) {
    return {
      enabled: false,
      startIndex: 0,
      endIndex: count,
      paddingTop: 0,
      paddingBottom: 0,
    }
  }

  const startIndex = Math.max(0, Math.min(count, windowState.start))
  const endIndex = Math.max(startIndex, Math.min(count, windowState.end))
  const paddingTop = tree.prefixSum(startIndex)
  const paddingBottom = Math.max(0, tree.total() - tree.prefixSum(endIndex))

  return {
    enabled: true,
    startIndex,
    endIndex,
    paddingTop,
    paddingBottom,
  }
}
