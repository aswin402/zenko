"use client";

import { useCallback, useState } from "react";
import { getFallbackFaviconUrl, getFaviconUrl } from "@/components/beui-kit/lib/favicon";

export function useFavicon(url?: string) {
  const primary = url ? getFaviconUrl(url) : null;
  const fallback = url ? getFallbackFaviconUrl(url) : null;
  const [stage, setStage] = useState<0 | 1 | 2>(0);
  const src = stage === 0 ? primary : stage === 1 ? fallback : null;

  const ref = useCallback(
    (img: HTMLImageElement | null) => {
      if (!img || !src) return;

      let released = false;
      img.decode().catch(() => {
        if (!released) setStage((s) => (s === 0 ? 1 : 2));
      });

      return () => {
        released = true;
      };
    },
    [src],
  );

  return { src, ref };
}
