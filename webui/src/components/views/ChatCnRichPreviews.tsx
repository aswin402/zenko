/**
 * Live interactive Appearance Studio previews for ChatCN Rich Content,
 * Specialized Tools, Planning & Agents, and Notices & Telemetry components.
 *
 * Every preview strictly inherits Zenko's active global 60/30/10 theme, icon family,
 * and Chat Page chrome settings (borders, corners, backgrounds).
 */
import { createContext, useContext, useEffect, useState, type ReactNode } from 'react'
import type { UiCustomization } from '@/lib/types'
import { resolveComponentChrome } from '@/lib/chrome'
import { cn } from '@/lib/utils'
import {
  parseUnifiedDiffToBeuiLines,
} from '@/components/chat/ChatCnToolRenderer'
import { AgentActivity as BeuiAgentActivity } from '@/components/beui-kit/components/agents/agent-activity'
import { ApprovalCard as BeuiApprovalCard } from '@/components/beui-kit/components/agents/approval-card'
import { ToolApproval as BeuiToolApproval, ToolApprovalCode as BeuiToolApprovalCode } from '@/components/beui-kit/components/agents/tool-approval'
import { ToolResult as BeuiToolResult, ToolResultOutput as BeuiToolResultOutput } from '@/components/beui-kit/components/agents/tool-result'
import { Citations as BeuiCitations } from '@/components/beui-kit/components/agents/citations'
import { CodeBlock as BeuiCodeBlock } from '@/components/beui-kit/components/agents/code-block'
import { FileDiff as BeuiFileDiff } from '@/components/beui-kit/components/agents/file-diff'
import { StreamingResponse as BeuiStreamingResponse } from '@/components/beui-kit/components/agents/streaming-response'
import { TodoList as BeuiTodoList } from '@/components/beui-kit/components/agents/todo-list'
import { Markdown } from '@/components/ui/chatcn/markdown'
import { StreamingText } from '@/components/ui/chatcn/streaming-text'
import { CodeBlock } from '@/components/ui/chatcn/code-block'
import { InlineCode } from '@/components/ui/chatcn/inline-code'
import { Table } from '@/components/ui/chatcn/table'
import { MathFormula } from '@/components/ui/chatcn/math'
import { Mermaid } from '@/components/ui/chatcn/mermaid'
import { FileCard } from '@/components/ui/chatcn/file-card'
import { JsonViewer } from '@/components/ui/chatcn/json-viewer'
import { AnsiOutput } from '@/components/ui/chatcn/ansi-output'
import { Snippet } from '@/components/ui/chatcn/snippet'
import { Sources } from '@/components/ui/chatcn/sources'
import { ToolCall } from '@/components/ui/chatcn/tool-call'
import { ToolWebFetch } from '@/components/ui/chatcn/tool-web-fetch'
import { ToolWebSearch } from '@/components/ui/chatcn/tool-web-search'
import { ToolBrowser } from '@/components/ui/chatcn/tool-browser'
import { ToolMemory } from '@/components/ui/chatcn/tool-memory'
import { ToolFileRead } from '@/components/ui/chatcn/tool-file-read'
import { ToolFileEdit } from '@/components/ui/chatcn/tool-file-edit'
import { ToolFileWrite } from '@/components/ui/chatcn/tool-file-write'
import { ToolSearchCode } from '@/components/ui/chatcn/tool-search-code'
import { ToolBash } from '@/components/ui/chatcn/tool-bash'
import { ToolCodeExec } from '@/components/ui/chatcn/tool-code-exec'
import { ToolMcp } from '@/components/ui/chatcn/tool-mcp'
import { ToolFallback } from '@/components/ui/chatcn/tool-fallback'
import { ChangedFiles } from '@/components/ui/chatcn/changed-files'
import { TestResults } from '@/components/ui/chatcn/test-results'
import { StackTrace } from '@/components/ui/chatcn/stack-trace'
import { Plan } from '@/components/ui/chatcn/plan'
import { TodoList } from '@/components/ui/chatcn/todo-list'
import { Task } from '@/components/ui/chatcn/task'
import { Subagent } from '@/components/ui/chatcn/subagent'
import { Handoff } from '@/components/ui/chatcn/handoff'
import { AgentCard } from '@/components/ui/chatcn/agent-card'
import { Questionnaire } from '@/components/ui/chatcn/questionnaire'
import { CommitCard } from '@/components/ui/chatcn/commit-card'
import { ResearchProgress } from '@/components/ui/chatcn/research-progress'
import { RetrievedChunks } from '@/components/ui/chatcn/retrieved-chunks'
import { FollowUps } from '@/components/ui/chatcn/follow-ups'
import { ConfirmationCard } from '@/components/ui/chatcn/confirmation-card'
import { BackgroundRun } from '@/components/ui/chatcn/background-run'
import { GenerationStats } from '@/components/ui/chatcn/generation-stats'
import { MemoryChip } from '@/components/ui/chatcn/memory-chip'
import { CostDisplay } from '@/components/ui/chatcn/cost-display'
import { SystemNotice } from '@/components/ui/chatcn/system-notice'
import { RateLimitBanner } from '@/components/ui/chatcn/rate-limit-banner'
import { SafetyNotice } from '@/components/ui/chatcn/safety-notice'
import { AgentNotification } from '@/components/ui/chatcn/agent-notification'

export const PreviewChromeKeyContext = createContext<string | null>(null)

export function ChatCnPreviewStage({
  ui,
  children,
  maxWidth = 'max-w-[640px]',
}: {
  ui: UiCustomization
  children: ReactNode
  maxWidth?: string
}) {
  const chatSlot = ui.components.chat_page
  const autoChromeKey = useContext(PreviewChromeKeyContext)
  const autoChrome = autoChromeKey
    ? resolveComponentChrome(chatSlot, autoChromeKey, { padIfStyled: 'p-2.5' })
    : ''
  return (
    <div
      data-chat-bg={chatSlot.background || 'clean'}
      className={`zenko-chat-bg w-full ${maxWidth} rounded-chatcn-xl bg-chatcn-bg p-6 shadow-chatcn-border`}
    >
      {autoChrome ? <div className={cn('min-w-0', autoChrome)}>{children}</div> : children}
    </div>
  )
}

const SAMPLE_TS_CODE = `export async function getRuns(limit = 20) {
  return db.runs.findMany({
    take: limit,
    orderBy: { createdAt: "desc" },
  })
}`

const SAMPLE_DIFF_PATCH = `--- a/src/lib/runs.ts
+++ b/src/lib/runs.ts
@@ -12,5 +12,5 @@
 export async function getRuns() {
-  return db.runs.findMany({ include: { logs: true } })
+  return db.runs.findMany({ take: 20, orderBy: { createdAt: "desc" } })
 }`

const SAMPLE_MERMAID = `flowchart LR
  User["User Prompt"] --> Router["Zenko Orchestrator"]
  Router --> Graph["Knowledge Graph"]
  Router --> Tools["Tool Engine"]
  Tools --> Output["Streamed Answer"]`

const SAMPLE_JSON = {
  agent: 'zenko',
  mode: 'interleaved',
  latency_ms: 142,
  context: {
    tier1_frozen: 4200,
    memory_skills: 1840,
    tools: 2150,
  },
  ready: true,
}

const SAMPLE_ANSI = `\x1b[32m✓\x1b[0m \x1b[1mcrates/zenko-core\x1b[0m  108 passed  \x1b[90m(0.12s)\x1b[0m
\x1b[32m✓\x1b[0m \x1b[1mcrates/zenko-tools\x1b[0m 129 passed  \x1b[90m(0.54s)\x1b[0m
\x1b[36m→\x1b[0m All workspace checks passed with 0 warnings.`

function StreamingTextPreview({ ui, replayTick = 0 }: { ui: UiCustomization; replayTick?: number }) {
  const full =
    'Streaming cadence smooths irregular network bursts into a steady, readable flow while keeping the cursor alive until completion.'
  const [pos, setPos] = useState(full.length)
  const chatSlot = ui.components.chat_page
  const chrome = resolveComponentChrome(chatSlot, 'streaming', { padIfStyled: 'px-3 py-2' })

  useEffect(() => {
    setPos(12)
    const id = window.setInterval(() => {
      setPos((n) => (n >= full.length ? full.length : n + 14))
    }, 85)
    return () => window.clearInterval(id)
  }, [replayTick])

  if (chatSlot.streaming_style === 'beui_streaming') {
    return (
      <ChatCnPreviewStage ui={ui}>
        <BeuiStreamingResponse
          status={pos < full.length ? 'streaming' : 'complete'}
          copyText={full}
          className={chrome}
        >
          <p className="text-sm leading-relaxed text-[var(--fg)]">{full.slice(0, pos)}</p>
        </BeuiStreamingResponse>
      </ChatCnPreviewStage>
    )
  }

  return (
    <ChatCnPreviewStage ui={ui}>
      <div className={chrome}>
        <StreamingText
          text={full.slice(0, pos)}
          streaming={pos < full.length}
          cadence={chatSlot.chatcn_streaming_cadence !== false}
          caret={chatSlot.chatcn_streaming_caret !== false}
        />
      </div>
    </ChatCnPreviewStage>
  )
}

function MarkdownPreview({ ui, replayTick = 0 }: { ui: UiCustomization; replayTick?: number }) {
  const chatSlot = ui.components.chat_page
  const density = (chatSlot.chatcn_markdown_density || 'default') as 'default' | 'comfortable'
  const sample = `### Query Optimization Summary

Removed the eager \`logs\` join from \`getRuns()\` and capped the listing query to **20** rows.

- Reduced P95 latency from **4.1 s** down to **140 ms**
- Preserved index scan on \`created_at DESC\``

  return (
    <ChatCnPreviewStage ui={ui} key={`md-${replayTick}`}>
      <Markdown
        density={density}
        caret={chatSlot.chatcn_streaming_caret !== false}
        codeBlock={{
          showLineNumbers: Boolean(chatSlot.chatcn_code_line_numbers),
          defaultWrap: Boolean(chatSlot.chatcn_code_wrap),
        }}
      >
        {sample}
      </Markdown>
    </ChatCnPreviewStage>
  )
}

export function renderChatCnRichStudioPreview(
  previewKey: string,
  ui: UiCustomization,
  replayTick = 0,
): ReactNode | null {
  const chatSlot = ui.components.chat_page
  const rawToolVariant = chatSlot.chatcn_tool_variant || 'inline'
  const toolVariant: 'inline' | 'card' = rawToolVariant === 'card' ? 'card' : 'inline'
  const fileVariant = (chatSlot.chatcn_file_card_variant || 'default') as 'default' | 'compact'
  const agentVariant = (chatSlot.chatcn_agent_card_variant || 'card') as 'card' | 'row'
  const costVariant = (chatSlot.chatcn_cost_variant || 'message') as 'message' | 'run'
  const rateLimitVariant = (chatSlot.chatcn_rate_limit_variant || 'inline') as 'inline' | 'docked'
  const codeBlockChrome = resolveComponentChrome(chatSlot, 'code_block')
  const sourcesChrome = resolveComponentChrome(chatSlot, 'sources')
  const toolChrome = resolveComponentChrome(chatSlot, 'tool_call')
  const fileDiffChrome = resolveComponentChrome(chatSlot, 'file_diff')
  const approvalChrome = resolveComponentChrome(chatSlot, 'approval')
  const todoChrome = resolveComponentChrome(chatSlot, 'todo_list')

  const MAP: Record<string, () => ReactNode> = {
    // ── Markdown & Rich Content ──────────────────────────────────────────────
    chatcn_markdown: () => <MarkdownPreview ui={ui} replayTick={replayTick} />,
    chatcn_streaming_text: () => <StreamingTextPreview ui={ui} replayTick={replayTick} />,
    chatcn_code_block: () => (
      <ChatCnPreviewStage ui={ui}>
        {chatSlot.code_block_style === 'beui_code_block' ? (
          <BeuiCodeBlock
            code={SAMPLE_TS_CODE}
            language="typescript"
            filename="src/lib/runs.ts"
            showLineNumbers={Boolean(chatSlot.chatcn_code_line_numbers)}
            className={codeBlockChrome}
          />
        ) : (
          <CodeBlock
            code={SAMPLE_TS_CODE}
            language="typescript"
            showLineNumbers={Boolean(chatSlot.chatcn_code_line_numbers)}
            defaultWrap={Boolean(chatSlot.chatcn_code_wrap)}
            className={codeBlockChrome}
          />
        )}
      </ChatCnPreviewStage>
    ),
    chatcn_inline_code: () => (
      <ChatCnPreviewStage ui={ui}>
        <p className="chatcn-text-15 text-chatcn-fg leading-relaxed">
          Call <InlineCode>just verify</InlineCode> after updating{' '}
          <InlineCode>crates/zenko-core/src/ui.rs</InlineCode> to rebuild{' '}
          <InlineCode>webui/dist</InlineCode> and verify all workspace tests.
        </p>
      </ChatCnPreviewStage>
    ),
    chatcn_table: () => (
      <ChatCnPreviewStage ui={ui}>
        <Table>
          <thead>
            <tr>
              <th>Metric</th>
              <th>Before</th>
              <th>After</th>
            </tr>
          </thead>
          <tbody>
            <tr>
              <td>P95 Query Latency</td>
              <td>4,120 ms</td>
              <td>140 ms</td>
            </tr>
            <tr>
              <td>Rows Scanned</td>
              <td>18,400</td>
              <td>20</td>
            </tr>
            <tr>
              <td>Memory RSS</td>
              <td>94 MB</td>
              <td>38 MB</td>
            </tr>
          </tbody>
        </Table>
      </ChatCnPreviewStage>
    ),
    chatcn_math: () => (
      <ChatCnPreviewStage ui={ui}>
        <div className="flex flex-col gap-3">
          <MathFormula
            tex={String.raw`\text{Attention}(Q, K, V) = \text{softmax}\!\left(\frac{QK^\top}{\sqrt{d_k}}\right)V`}
            display
          />
          <p className="chatcn-text-13 text-chatcn-fg-muted">
            Inline complexity <MathFormula tex={String.raw`\mathcal{O}(n \log n)`} /> scales cleanly.
          </p>
        </div>
      </ChatCnPreviewStage>
    ),
    chatcn_mermaid: () => (
      <ChatCnPreviewStage ui={ui}>
        <Mermaid chart={SAMPLE_MERMAID} title="Zenko Turn Pipeline" />
      </ChatCnPreviewStage>
    ),
    chatcn_file_card: () => (
      <ChatCnPreviewStage ui={ui}>
        <div className="flex flex-col gap-2">
          <FileCard
            name="architecture-audit.md"
            size={18420}
            type="text/markdown"
            detail="Generated report"
            variant={fileVariant}
          />
          <FileCard
            name="schema-snapshot.json"
            size={4210}
            type="application/json"
            detail="Workspace export"
            variant={fileVariant}
          />
        </div>
      </ChatCnPreviewStage>
    ),
    chatcn_json_viewer: () => (
      <ChatCnPreviewStage ui={ui}>
        <JsonViewer data={SAMPLE_JSON} label="telemetry.json" defaultExpandDepth={2} />
      </ChatCnPreviewStage>
    ),
    chatcn_ansi_output: () => (
      <ChatCnPreviewStage ui={ui}>
        <AnsiOutput
          text={SAMPLE_ANSI}
          command="cargo test --workspace"
          exitCode={0}
          durationMs={660}
        />
      </ChatCnPreviewStage>
    ),
    chatcn_snippet: () => (
      <ChatCnPreviewStage ui={ui}>
        <Snippet code="just verify && cargo run -- serve" prefix="$" />
      </ChatCnPreviewStage>
    ),
    chatcn_sources: () => (
      <ChatCnPreviewStage ui={ui}>
        {chatSlot.citations_style === 'beui_kit_citations' ? (
          <BeuiCitations
            defaultOpen
            className={sourcesChrome}
            citations={[
              {
                id: '1',
                url: 'https://chatcn.dev/docs/installation',
                title: 'ChatCN Documentation — Installation & Primitives',
                domain: 'chatcn.dev',
              },
              {
                id: '2',
                url: 'https://github.com/aswin402/zenko',
                title: 'Zenko — Native Rust Autonomous Agent',
                domain: 'github.com',
              },
            ]}
          />
        ) : (
          <Sources
            className={sourcesChrome}
            sources={[
              {
                id: '1',
                url: 'https://chatcn.dev/docs/installation',
                title: 'ChatCN Documentation — Installation & Primitives',
                domain: 'chatcn.dev',
              },
              {
                id: '2',
                url: 'https://github.com/aswin402/zenko',
                title: 'Zenko — Native Rust Autonomous Agent',
                domain: 'github.com',
              },
            ]}
          />
        )}
      </ChatCnPreviewStage>
    ),

    // ── Specialized Tools ────────────────────────────────────────────────────
    chatcn_tool_call: () => (
      <ChatCnPreviewStage ui={ui}>
        {rawToolVariant === 'beui_activity' ? (
          <BeuiAgentActivity
            status="complete"
            duration={2}
            defaultOpen
            className={toolChrome}
            items={[
              { id: '1', type: 'tool', action: 'read', target: 'src/lib/runs.ts' },
              { id: '2', type: 'tool', action: 'edit', target: 'src/lib/runs.ts', additions: 4, deletions: 2 },
              { id: '3', type: 'tool', action: 'run', target: 'cargo test --workspace' },
            ]}
          />
        ) : rawToolVariant === 'beui_tool_result' ? (
          <BeuiToolResult
            tool="search_files"
            title="Search code · src/lib/runs.ts"
            kind="custom"
            status="success"
            meta="0.4s"
            defaultOpen
            className={toolChrome}
          >
            <BeuiToolResultOutput language="typescript">
              {'src/lib/runs.ts:14  export async function getRuns() {\n  return db.runs.findMany({ take: 20 })\n}'}
            </BeuiToolResultOutput>
          </BeuiToolResult>
        ) : (
          <div className="flex flex-col gap-1.5">
            <ToolCall
              name="search_files"
              title="Search code"
              detail="src/lib/runs.ts"
              state="output-available"
              variant={toolVariant}
              className={toolChrome}
              durationMs={412}
              input={{ path: 'src', query: 'getRuns' }}
              output="src/lib/runs.ts:14  export async function getRuns()"
            />
            <ToolCall
              name="shell_exec"
              title="Run command"
              detail="cargo test --workspace"
              state="approval-requested"
              variant={toolVariant}
              className={toolChrome}
              input={{ command: 'cargo test --workspace' }}
              approval={{ id: 'demo-app', reason: 'Run workspace test suite' }}
            />
          </div>
        )}
      </ChatCnPreviewStage>
    ),
    chatcn_approval: () => {
      const style = chatSlot.approval_style || 'chatcn_approval'
      return (
        <ChatCnPreviewStage ui={ui}>
          {style === 'beui_approval_card' ? (
            <BeuiApprovalCard
              title="Approve shell_exec?"
              description="Run cargo test --workspace inside /workspace/zenko"
              status="pending"
              onApprove={() => {}}
              onReject={() => {}}
              className={approvalChrome}
            />
          ) : style === 'beui_tool_approval' ? (
            <BeuiToolApproval
              tool="shell_exec"
              title="Allow Run command?"
              description="Execute workspace test suite before tagging v0.1.144."
              status="pending"
              defaultOpen
              parameters={[
                {
                  id: 'cmd',
                  label: 'Command',
                  value: <BeuiToolApprovalCode code="cargo test --workspace --locked" language="bash" />,
                },
              ]}
              onApprove={() => {}}
              onAlwaysAllow={() => {}}
              onDeny={() => {}}
              className={approvalChrome}
            />
          ) : (
            <ToolCall
              name="shell_exec"
              title="Run command"
              detail="cargo test --workspace"
              state="approval-requested"
              variant={toolVariant}
              className={approvalChrome}
              input={{ command: 'cargo test --workspace' }}
              approval={{ id: 'demo-approval', reason: 'Permission required for shell_exec.' }}
              onApprove={() => {}}
              onDeny={() => {}}
            />
          )}
        </ChatCnPreviewStage>
      )
    },
    chatcn_tool_web_fetch: () => (
      <ChatCnPreviewStage ui={ui}>
        <ToolWebFetch
          name="web_fetch"
          state="output-available"
          variant={toolVariant}
          className={resolveComponentChrome(chatSlot, 'chatcn_tool_web_fetch')}
          durationMs={680}
          url="https://chatcn.dev/docs/installation"
          pageTitle="ChatCN — Component Registry"
          status={200}
          excerpt="Accessible, theme-driven chat primitives built for Radix UI and Tailwind CSS v4."
          defaultOpen
        />
      </ChatCnPreviewStage>
    ),
    chatcn_tool_web_search: () => (
      <ChatCnPreviewStage ui={ui}>
        <ToolWebSearch
          name="zsearch"
          state="output-available"
          variant={toolVariant}
          className={resolveComponentChrome(chatSlot, 'chatcn_tool_web_search')}
          durationMs={490}
          query="RFC 7519 JWT algorithm confusion prevention"
          defaultOpen
          results={[
            {
              id: 'ws1',
              url: 'https://datatracker.ietf.org/doc/html/rfc7519',
              title: 'RFC 7519 — JSON Web Token (JWT)',
              domain: 'datatracker.ietf.org',
              snippet: 'Applications MUST validate the alg header parameter against an explicit allowlist.',
            },
            {
              id: 'ws2',
              url: 'https://owasp.org/www-project-web-security-testing-guide/',
              title: 'OWASP WSTG — Testing JSON Web Tokens',
              domain: 'owasp.org',
              snippet: 'Reject alg=none tokens and never mix asymmetric public keys with HMAC verification.',
            },
          ]}
        />
      </ChatCnPreviewStage>
    ),
    chatcn_tool_browser: () => (
      <ChatCnPreviewStage ui={ui}>
        <ToolBrowser
          name="zbrowser"
          state="output-available"
          variant={toolVariant}
          className={resolveComponentChrome(chatSlot, 'chatcn_tool_browser')}
          durationMs={1420}
          url="https://chatcn.dev/docs/installation"
          pageTitle="ChatCN — Installation"
          defaultOpen
          steps={[
            { kind: 'navigate', url: 'https://chatcn.dev/docs/installation', status: 'done' },
            { kind: 'click', target: 'Radix UI Registry', status: 'done' },
            { kind: 'screenshot', target: 'Captured registry index', status: 'done' },
          ]}
        />
      </ChatCnPreviewStage>
    ),
    chatcn_tool_memory: () => (
      <ChatCnPreviewStage ui={ui}>
        <div className="flex flex-col gap-2">
          <ToolMemory
            name="memory_manage"
            action="update"
            state="output-available"
            variant={toolVariant}
            className={resolveComponentChrome(chatSlot, 'chatcn_tool_memory')}
            durationMs={34}
            previous="Use global border/background chrome across all chat components."
            memory="Keep Border, Corner Radius, and Background independent per component; share only global Theme, Fonts, and Icons."
            onUndo={() => {}}
            onManage={() => {}}
            defaultOpen
          />
        </div>
      </ChatCnPreviewStage>
    ),
    chatcn_tool_file_read: () => (
      <ChatCnPreviewStage ui={ui}>
        <ToolFileRead
          name="read_file"
          state="output-available"
          variant={toolVariant}
          durationMs={28}
          path="src/lib/runs.ts"
          startLine={12}
          endLine={18}
          content={SAMPLE_TS_CODE}
          defaultOpen
        />
      </ChatCnPreviewStage>
    ),
    chatcn_tool_file_edit: () => (
      <ChatCnPreviewStage ui={ui}>
        {chatSlot.diff_style === 'beui_file_diff' ? (
          <BeuiFileDiff
            file="src/lib/runs.ts"
            lines={parseUnifiedDiffToBeuiLines(SAMPLE_DIFF_PATCH)}
            status="complete"
            defaultOpen
            className={fileDiffChrome}
          />
        ) : (
          <ToolFileEdit
            name="edit_file"
            state="output-available"
            variant={toolVariant}
            className={fileDiffChrome}
            durationMs={94}
            path="src/lib/runs.ts"
            diff={SAMPLE_DIFF_PATCH}
            defaultOpen
          />
        )}
      </ChatCnPreviewStage>
    ),
    chatcn_tool_file_write: () => (
      <ChatCnPreviewStage ui={ui}>
        <ToolFileWrite
          name="write_file"
          state="output-available"
          variant={toolVariant}
          durationMs={44}
          path="src/lib/cache.ts"
          content="export const CACHE_TTL_MS = 60_000\nexport const MAX_ENTRIES = 256"
          overwrite
          defaultOpen
        />
      </ChatCnPreviewStage>
    ),
    chatcn_tool_search_code: () => (
      <ChatCnPreviewStage ui={ui}>
        <ToolSearchCode
          name="search_code"
          state="output-available"
          variant={toolVariant}
          durationMs={125}
          query="getRuns"
          matches={[
            { path: 'src/lib/runs.ts', line: 12, text: 'export async function getRuns() {' },
            { path: 'src/routes/runs.tsx', line: 28, text: 'const runs = await getRuns()' },
          ]}
          defaultOpen
        />
      </ChatCnPreviewStage>
    ),
    chatcn_tool_bash: () => (
      <ChatCnPreviewStage ui={ui}>
        <ToolBash
          name="shell_exec"
          state="output-available"
          variant={toolVariant}
          durationMs={660}
          command="cargo test --workspace"
          cwd="/workspace/zenko"
          exitCode={0}
          output={SAMPLE_ANSI}
          defaultOpen
        />
      </ChatCnPreviewStage>
    ),
    chatcn_tool_code_exec: () => (
      <ChatCnPreviewStage ui={ui}>
        <ToolCodeExec
          name="code_exec"
          state="output-available"
          variant={toolVariant}
          durationMs={310}
          language="python"
          code={'latencies = [120, 145, 138, 152]\nprint(f"p50 = {sorted(latencies)[2]}ms")'}
          stdout="p50 = 145ms"
          result="145"
          defaultOpen
        />
      </ChatCnPreviewStage>
    ),
    chatcn_tool_mcp: () => (
      <ChatCnPreviewStage ui={ui}>
        <ToolMcp
          name="mcp__github__list_pull_requests"
          state="output-available"
          variant={toolVariant}
          durationMs={410}
          server="github"
          tool="list_pull_requests"
          input={{ repo: 'aswin402/zenko', state: 'open' }}
          output={{ count: 2, latest: 'v0.1.142 ChatCN suite' }}
          defaultOpen
        />
      </ChatCnPreviewStage>
    ),
    chatcn_tool_fallback: () => (
      <ChatCnPreviewStage ui={ui}>
        <ToolFallback
          name="knowledge_graph"
          title="Knowledge graph"
          state="output-available"
          variant={toolVariant}
          className={resolveComponentChrome(chatSlot, 'chatcn_tool_fallback')}
          durationMs={52}
          input={{ action: 'query', topic: 'orchestrator' }}
          output="Matched 6 nodes and 11 edges across skills & memories."
          defaultOpen
        />
      </ChatCnPreviewStage>
    ),
    chatcn_changed_files: () => (
      <ChatCnPreviewStage ui={ui}>
        <ChangedFiles
          variant="card"
          className={resolveComponentChrome(chatSlot, 'chatcn_changed_files')}
          defaultValue="webui/src/components/chat/ThinkingActivityKit.tsx"
          reviewed={['crates/zenko-core/src/ui.rs']}
          files={[
            { path: 'webui/src/components/chat/ThinkingActivityKit.tsx', status: 'added', additions: 437, deletions: 0 },
            { path: 'webui/src/components/chat/AgentResponseFlow.tsx', status: 'modified', additions: 14, deletions: 139 },
            { path: 'crates/zenko-core/src/ui.rs', status: 'modified', additions: 42, deletions: 4 },
          ]}
        />
      </ChatCnPreviewStage>
    ),
    chatcn_test_results: () => (
      <ChatCnPreviewStage ui={ui}>
        <TestResults
          title="cargo test --workspace"
          durationMs={1420}
          onRerunFailed={() => {}}
          className={resolveComponentChrome(chatSlot, 'chatcn_test_results')}
          tests={[
            {
              id: 't-1',
              name: 'studio_schema_enforces_global_theme_colors_and_fonts_only',
              file: 'crates/zenko-core/src/studio_schema/tree.rs',
              status: 'passed',
              durationMs: 12,
            },
            {
              id: 't-2',
              name: 'every_component_has_independent_surface_chrome',
              file: 'crates/zenko-core/src/studio_schema/tree.rs',
              status: 'passed',
              durationMs: 18,
            },
            {
              id: 't-3',
              name: 'rejects_unpinned_jwt_none_algorithm',
              file: 'src/middleware/auth.test.ts',
              status: 'failed',
              durationMs: 44,
              error: {
                message: 'Expected HTTP 401 Unauthorized, received 200 OK',
                expected: '401',
                actual: '200',
              },
            },
          ]}
        />
      </ChatCnPreviewStage>
    ),
    chatcn_stack_trace: () => (
      <ChatCnPreviewStage ui={ui}>
        <StackTrace
          variant="card"
          appRoot="/workspace/zenko/"
          className={resolveComponentChrome(chatSlot, 'chatcn_stack_trace')}
          trace={`TypeError: Cannot read properties of undefined (reading 'algorithms')
    at verifyToken (/workspace/zenko/src/middleware/auth.ts:42:18)
    at authenticateRequest (/workspace/zenko/src/server/router.ts:118:24)
    at processTicksAndRejections (node:internal/process/task_queues:95:5)`}
        />
      </ChatCnPreviewStage>
    ),

    // ── Planning, Agents & Git ───────────────────────────────────────────────
    chatcn_plan: () => (
      <ChatCnPreviewStage ui={ui}>
        <Plan
          title="Optimize runs endpoint latency"
          description="Trim eager log joins and cap pagination to 20 rows."
          state="running"
          steps={[
            { id: '1', title: 'Inspect getRuns query in src/lib/runs.ts', status: 'done' },
            { id: '2', title: 'Remove eager logs join and add limit=20', status: 'in-progress' },
            { id: '3', title: 'Run integration tests and verify P95 < 200ms', status: 'pending' },
          ]}
        />
      </ChatCnPreviewStage>
    ),
    chatcn_todo_list: () => (
      <ChatCnPreviewStage ui={ui}>
        {chatSlot.task_list_style === 'beui_todo' ? (
          <BeuiTodoList
            title="Session Tasks"
            defaultOpen
            className={todoChrome}
            items={[
              { id: '1', title: 'Fix duplicate thinking animation', status: 'completed' },
              { id: '2', title: 'Wire BeUI & ChatCN components', status: 'in-progress' },
              { id: '3', title: 'Run full workspace verification', status: 'pending' },
            ]}
          />
        ) : (
          <TodoList
            title="Session Tasks"
            className={todoChrome}
            items={[
              { id: '1', title: 'Fix duplicate thinking animation', status: 'done' },
              {
                id: '2',
                title: 'Wire specialized ChatCN tool renderers',
                activeTitle: 'Wiring specialized ChatCN tool renderers',
                status: 'in-progress',
              },
              { id: '3', title: 'Run full workspace verification', status: 'pending' },
            ]}
          />
        )}
      </ChatCnPreviewStage>
    ),
    chatcn_task: () => (
      <ChatCnPreviewStage ui={ui}>
        <div className="flex flex-col gap-2">
          <Task status="done" title="Index workspace symbols" durationMs={840} detail="184 files" />
          <Task
            status="in-progress"
            title="Verify Rust & WebUI build"
            activeTitle="Verifying Rust & WebUI build"
            detail="Running cargo test --workspace"
          />
        </div>
      </ChatCnPreviewStage>
    ),
    chatcn_subagent: () => (
      <ChatCnPreviewStage ui={ui}>
        <Subagent
          name="Codebase Researcher"
          status="done"
          task="Audit ChatStream and studio_schema bindings"
          summary="Verified all 58 ChatCN components and zero duplicate thinking loops."
          toolCount={6}
          durationMs={3400}
          defaultOpen
          steps={[
            { id: '1', label: 'Scan webui/src/components/ui/chatcn', status: 'done' },
            { id: '2', label: 'Verify Radix TooltipProvider root', status: 'done' },
          ]}
        />
      </ChatCnPreviewStage>
    ),
    chatcn_handoff: () => (
      <ChatCnPreviewStage ui={ui}>
        <Handoff
          from="Orchestrator"
          to="Security Auditor"
          reason="Verify tool approval policies before executing shell deployment"
          context="Target: crates/zenko-tools/src/shell.rs"
          status="done"
        />
      </ChatCnPreviewStage>
    ),
    chatcn_agent_card: () => (
      <ChatCnPreviewStage ui={ui}>
        <AgentCard
          name="Zenko Lead Engineer"
          description="Autonomous Rust & TypeScript systems engineer with workspace and browser tools."
          model="claude-sonnet-4-6"
          tools={['read_file', 'edit_file', 'shell_exec', 'knowledge_graph', 'zsearch']}
          status="running"
          variant={agentVariant}
        />
      </ChatCnPreviewStage>
    ),
    chatcn_questionnaire: () => (
      <ChatCnPreviewStage ui={ui}>
        <Questionnaire
          title="Before applying the migration"
          questions={[
            {
              id: 'scope',
              type: 'single',
              title: 'Which target should be updated?',
              options: [
                { id: 'local', label: 'Local workspace only', description: 'Fastest iteration' },
                { id: 'workspace_and_ci', label: 'Workspace + CI checks', description: 'Recommended' },
              ],
            },
          ]}
        />
      </ChatCnPreviewStage>
    ),
    chatcn_commit_card: () => (
      <ChatCnPreviewStage ui={ui}>
        <CommitCard
          state="created"
          className={resolveComponentChrome(chatSlot, 'chatcn_commit_card')}
          message="fix(chat): eliminate duplicate thinking shimmer and wire full ChatCN suite"
          sha="9394809"
          branch="main"
          files={[
            { path: 'webui/src/components/chat/ChatStream.tsx', status: 'modified', additions: 142, deletions: 48 },
            { path: 'webui/src/components/chat/PromptComposer.tsx', status: 'modified', additions: 34, deletions: 12 },
          ]}
        />
      </ChatCnPreviewStage>
    ),
    chatcn_research_progress: () => (
      <ChatCnPreviewStage ui={ui}>
        <ResearchProgress
          title="Benchmark local Rust embedding indexes under 64 MB RAM"
          status="running"
          phase="reading"
          sourcesFound={18}
          sourcesRead={9}
          startedAt={Date.now() - 14_000}
          className={resolveComponentChrome(chatSlot, 'chatcn_research_progress')}
          plan={[
            { id: 'rp-1', title: 'Collect SQLite vec0 & FTS5 hybrid benchmarks', status: 'done' },
            { id: 'rp-2', title: 'Compare memory footprints across 10k–100k nodes', status: 'active' },
            { id: 'rp-3', title: 'Synthesize implementation recommendations', status: 'pending' },
          ]}
          current={{
            kind: 'read',
            text: 'SQLite WAL page cache tuning under bounded RSS',
            url: 'https://sqlite.org/wal.html',
          }}
          onCancel={() => {}}
        />
      </ChatCnPreviewStage>
    ),
    chatcn_retrieved_chunks: () => (
      <ChatCnPreviewStage ui={ui}>
        <RetrievedChunks
          title="Knowledge Graph & Vault Retrieval"
          query="SQLite WAL bounded cache mimalloc"
          threshold={0.72}
          className={resolveComponentChrome(chatSlot, 'chatcn_retrieved_chunks')}
          chunks={[
            {
              id: 'rc-1',
              source: 'AGENTS.md',
              location: 'Section 4 · Low-RAM Discipline',
              score: 0.94,
              tokens: 128,
              used: true,
              text: 'Use mimalloc, rustls (zero OpenSSL), bounded Tokio workers, SQLite WAL with bounded cache, and event-driven async tasks.',
            },
            {
              id: 'rc-2',
              source: 'crates/zenko-memory/src/db.rs',
              location: 'L48-L62',
              score: 0.86,
              tokens: 94,
              used: true,
              text: 'PRAGMA journal_mode = WAL; PRAGMA cache_size = -8000; PRAGMA busy_timeout = 5000;',
            },
          ]}
        />
      </ChatCnPreviewStage>
    ),
    chatcn_follow_ups: () => (
      <ChatCnPreviewStage ui={ui}>
        <FollowUps
          label="Suggested next steps"
          className={resolveComponentChrome(chatSlot, 'chatcn_follow_ups')}
          items={[
            'Run cargo test across zenko-core and zenko-runtime',
            'Profile VmRSS before and after WAL checkpointing',
            'Inspect Knowledge Graph links for memory_manage',
          ]}
          onSelect={() => {}}
        />
      </ChatCnPreviewStage>
    ),
    chatcn_confirmation_card: () => (
      <ChatCnPreviewStage ui={ui}>
        <ConfirmationCard
          title="Tag and push release v0.1.147"
          source="Requested by Release Orchestrator"
          description="Creates annotated git tag v0.1.147 on main and pushes commits + tag to origin."
          confirmLabel="Push release"
          armDelayMs={0}
          className={resolveComponentChrome(chatSlot, 'chatcn_confirmation_card')}
          details={[
            { label: 'Branch', value: 'main', detail: 'fast-forward clean' },
            { label: 'Checks', value: 'just verify passed', detail: '0 warnings · all tests green' },
          ]}
          onConfirm={() => ({ reference: 'v0.1.147' })}
          onCancel={() => {}}
        />
      </ChatCnPreviewStage>
    ),
    chatcn_background_run: () => (
      <ChatCnPreviewStage ui={ui}>
        <BackgroundRun
          title="Index workspace Knowledge Graph & skills"
          status="running"
          context="zenko · main"
          step="Linking 42 skill nodes to entity clusters"
          steps={{ done: 5, total: 8 }}
          startedAt={Date.now() - 18_000}
          className={resolveComponentChrome(chatSlot, 'chatcn_background_run')}
          onOpen={() => {}}
          onCancel={() => {}}
        />
      </ChatCnPreviewStage>
    ),
    chatcn_generation_stats: () => (
      <ChatCnPreviewStage ui={ui}>
        <GenerationStats
          variant="panel"
          model="MiniMax-M3.1-Flash"
          ttftMs={240}
          tokensPerSecond={92.4}
          inputTokens={18_420}
          cachedInputTokens={12_800}
          outputTokens={1_140}
          reasoningTokens={420}
          durationMs={12_340}
          cost={0.0084}
          finishReason="stop"
          className={resolveComponentChrome(chatSlot, 'chatcn_generation_stats')}
        />
      </ChatCnPreviewStage>
    ),

    // ── Notices, Memory & Telemetry ──────────────────────────────────────────
    chatcn_memory_chip: () => (
      <ChatCnPreviewStage ui={ui}>
        <MemoryChip
          memories={[
            { id: 'm1', text: 'Strictly follow 60/30/10 Obsidian Vermilion theme tokens' },
            { id: 'm2', text: 'Always verify builds with just verify before shipping' },
          ]}
        />
      </ChatCnPreviewStage>
    ),
    chatcn_cost_display: () => (
      <ChatCnPreviewStage ui={ui}>
        <CostDisplay
          cost={0.0142}
          variant={costVariant}
          model="claude-sonnet-4-6"
          breakdown={[
            { key: 'input', label: 'Input tokens', tokens: 6420, cost: 0.0064 },
            { key: 'cache', label: 'Cache read', tokens: 12800, cost: 0.0012 },
            { key: 'output', label: 'Output tokens', tokens: 1120, cost: 0.0066 },
          ]}
        />
      </ChatCnPreviewStage>
    ),
    chatcn_system_notice: () => (
      <ChatCnPreviewStage ui={ui}>
        <SystemNotice time="Just now">
          Compacted 18 older messages into a summary — freed 42,600 context tokens.
        </SystemNotice>
      </ChatCnPreviewStage>
    ),
    chatcn_rate_limit_banner: () => (
      <ChatCnPreviewStage ui={ui}>
        <RateLimitBanner
          state="reached"
          variant={rateLimitVariant}
          model="claude-sonnet-4-6"
          fallbackModel="MiniMax-M3.1-Flash"
          resetsAt={Date.now() + 45_000}
          onSwitchModel={() => {}}
        />
      </ChatCnPreviewStage>
    ),
    chatcn_safety_notice: () => (
      <ChatCnPreviewStage ui={ui}>
        <SafetyNotice
          kind="warning"
          title="Zenko Shield paused a destructive command"
          alternatives={[
            { label: 'Preview affected files first', prompt: 'List files that would be removed' },
            { label: 'Use targeted cleanup', prompt: 'Clean only stale target artifacts' },
          ]}
        >
          Recursive deletion outside the workspace root requires explicit manual approval.
        </SafetyNotice>
      </ChatCnPreviewStage>
    ),
    chatcn_agent_notification: () => (
      <ChatCnPreviewStage ui={ui}>
        <AgentNotification
          kind="done"
          title="Background test suite passed"
          description="All 243 Rust workspace tests and WebUI build checks succeeded."
          run="just verify"
          action={{ label: 'View logs', onClick: () => {} }}
        />
      </ChatCnPreviewStage>
    ),
  }

  const EXPLICIT_RICH_CHROME_KEYS = new Set([
    'chatcn_streaming_text',
    'chatcn_code_block',
    'chatcn_sources',
    'chatcn_tool_call',
    'chatcn_approval',
    'chatcn_tool_web_fetch',
    'chatcn_tool_web_search',
    'chatcn_tool_browser',
    'chatcn_tool_memory',
    'chatcn_tool_file_edit',
    'chatcn_tool_fallback',
    'chatcn_changed_files',
    'chatcn_test_results',
    'chatcn_stack_trace',
    'chatcn_todo_list',
    'chatcn_commit_card',
    'chatcn_research_progress',
    'chatcn_retrieved_chunks',
    'chatcn_follow_ups',
    'chatcn_confirmation_card',
    'chatcn_background_run',
    'chatcn_generation_stats',
  ])

  const fn = MAP[previewKey]
  if (!fn) return null
  if (EXPLICIT_RICH_CHROME_KEYS.has(previewKey)) return fn()
  return (
    <PreviewChromeKeyContext.Provider value={previewKey}>
      {fn()}
    </PreviewChromeKeyContext.Provider>
  )
}
