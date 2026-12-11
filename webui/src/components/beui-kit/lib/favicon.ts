/** Extract a clean host (without leading `www.`) from a URL or bare domain string. */
export function extractFaviconHost(value?: string): string | null {
  if (!value) return null;
  const trimmed = value.trim();
  if (!trimmed) return null;
  try {
    const parsed = new URL(trimmed.includes("://") ? trimmed : `https://${trimmed}`);
    const host = parsed.hostname.replace(/^www\./i, "").trim();
    return host.includes(".") ? host : null;
  } catch {
    return null;
  }
}

/** Primary reliable favicon URL (Google S2 favicon service -> sharp 32px site icon). */
export function getFaviconUrl(value?: string): string | null {
  const host = extractFaviconHost(value);
  if (!host) return null;
  return `https://www.google.com/s2/favicons?domain=${encodeURIComponent(host)}&sz=32`;
}

/** Secondary fallback favicon URL (DuckDuckGo ip3 favicon mirror) when primary fails. */
export function getFallbackFaviconUrl(value?: string): string | null {
  const host = extractFaviconHost(value);
  if (!host) return null;
  return `https://icons.duckduckgo.com/ip3/${encodeURIComponent(host)}.ico`;
}
