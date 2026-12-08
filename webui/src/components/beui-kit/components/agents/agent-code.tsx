"use client";

import { Fragment, useMemo } from "react";
import { Prism } from "prism-react-renderer";
import { cn } from "@/lib/utils";

export type AgentCodeLanguage =
  | "bash"
  | "diff"
  | "json"
  | "text"
  | "tsx"
  | "typescript"
  | string;

export interface AgentCodeToken {
  content: string;
  offset: number;
  light?: string;
  dark?: string;
  tokenType?: string;
}

export type AgentCodeTokenLines = AgentCodeToken[][];

export interface AgentCodeProps {
  code: string;
  language?: AgentCodeLanguage;
  className?: string;
}

export interface AgentCodeLineProps {
  code: string;
  tokens?: AgentCodeToken[];
  className?: string;
}

const PRISM_LANG_MAP: Readonly<Record<string, string>> = {
  bash: "bash",
  sh: "bash",
  shell: "bash",
  diff: "diff",
  json: "json",
  tsx: "tsx",
  ts: "typescript",
  typescript: "typescript",
  js: "javascript",
  javascript: "javascript",
  jsx: "jsx",
  css: "css",
  rust: "rust",
  rs: "rust",
  python: "python",
  py: "python",
  sql: "sql",
  yaml: "yaml",
  markdown: "markdown",
  text: "text",
};

const TOKEN_COLOR_MAP: Readonly<Record<string, string>> = {
  comment: "var(--muted)",
  prolog: "var(--muted)",
  doctype: "var(--muted)",
  punctuation: "var(--muted)",
  keyword: "var(--accent)",
  tag: "var(--accent)",
  boolean: "var(--accent)",
  number: "var(--accent)",
  constant: "var(--accent)",
  symbol: "var(--accent)",
  inserted: "var(--success)",
  deleted: "var(--destructive)",
  string: "var(--fg)",
  char: "var(--fg)",
  builtin: "var(--fg)",
  function: "var(--fg)",
  "class-name": "var(--fg)",
  property: "var(--accent)",
  "attr-name": "var(--accent)",
  operator: "var(--muted)",
};

function flattenPrismTokens(
  tokens: Array<string | { type: string; content: unknown }>,
  out: Array<{ content: string; type: string }>,
  parentType = "plain",
) {
  for (const tok of tokens) {
    if (typeof tok === "string") {
      out.push({ content: tok, type: parentType });
    } else if (Array.isArray(tok.content)) {
      flattenPrismTokens(
        tok.content as Array<string | { type: string; content: unknown }>,
        out,
        tok.type || parentType,
      );
    } else if (typeof tok.content === "string") {
      out.push({ content: tok.content, type: tok.type || parentType });
    }
  }
}

export function useAgentCodeTokens(
  code: string,
  language: AgentCodeLanguage,
): AgentCodeTokenLines | null {
  return useMemo(() => {
    const langKey = PRISM_LANG_MAP[String(language || "text").toLowerCase()] || "text";
    const grammar = Prism.languages[langKey];
    if (!grammar || langKey === "text") return null;
    try {
      const raw = Prism.tokenize(code, grammar);
      const flat: Array<{ content: string; type: string }> = [];
      flattenPrismTokens(raw as Array<string | { type: string; content: unknown }>, flat);
      const lines: AgentCodeTokenLines = [[]];
      let offset = 0;
      for (const piece of flat) {
        const segments = piece.content.split("\n");
        for (let i = 0; i < segments.length; i++) {
          if (i > 0) {
            lines.push([]);
            offset += 1;
          }
          const seg = segments[i];
          if (seg.length > 0) {
            const color = TOKEN_COLOR_MAP[piece.type];
            lines[lines.length - 1].push({
              content: seg,
              offset,
              light: color,
              dark: color,
              tokenType: piece.type,
            });
            offset += seg.length;
          }
        }
      }
      return lines;
    } catch {
      return null;
    }
  }, [code, language]);
}

export function AgentCodeLine({
  code,
  tokens,
  className,
}: AgentCodeLineProps) {
  const tokenText = tokens?.map((token) => token.content).join("") ?? "";
  const usable = tokens && code.startsWith(tokenText) ? tokens : undefined;
  const rest = usable ? code.slice(tokenText.length) : "";
  return (
    <span className={className}>
      {usable
        ? usable.map((token) => (
            <span
              key={`${token.offset}-${token.content}`}
              style={token.dark ? { color: token.dark } : undefined}
            >
              {token.content}
            </span>
          ))
        : code}
      {rest}
    </span>
  );
}

export function AgentCode({
  code,
  language = "bash",
  className,
}: AgentCodeProps) {
  const tokens = useAgentCodeTokens(code, language);
  let offset = 0;
  const lines = code.split("\n").map((content) => {
    const line = { content, offset };
    offset += content.length + 1;
    return line;
  });

  return (
    <pre
      className={cn(
        "m-0 overflow-x-auto whitespace-pre font-mono text-xs leading-5 text-foreground/85",
        className,
      )}
    >
      <code>
        {lines.map((line, index) => (
          <Fragment key={line.offset}>
            <AgentCodeLine code={line.content} tokens={tokens?.[index]} />
            {index < lines.length - 1 ? "\n" : null}
          </Fragment>
        ))}
      </code>
    </pre>
  );
}
