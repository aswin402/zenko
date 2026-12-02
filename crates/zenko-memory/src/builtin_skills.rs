//! Compiled-in native Zenko Skills (0ms startup, zero external Node/Python, zero disk clutter).
//! User/workspace skills placed under `~/.zenko/skills/` or `.zenko/skills/` cleanly override
//! built-in skills by slug.

use crate::snapshot::SkillDoc;
use zenko_core::{SkillAuthor, SkillStatus};

struct BuiltinSkillSpec {
    slug: &'static str,
    name: &'static str,
    description: &'static str,
    triggers: &'static [&'static str],
    allowed_tools: &'static [&'static str],
    content: &'static str,
}

const BUILTIN_SKILL_SPECS: &[BuiltinSkillSpec] = &[
    BuiltinSkillSpec {
        slug: "frontend-taste",
        name: "Frontend Taste & Visual Finish Gate",
        description: "Anti-AI-slop frontend craft & real-browser visual finish gate: plain authentic copy, strict 60/30/10 palette, equal left/right content edges, one section per screen, real visuals never empty grounds, quiet purposeful motion, and mandatory multi-viewport `zbrowser` taste audit (1440/1024/768/390).",
        triggers: &[
            "landing page",
            "frontend",
            "ui",
            "redesign",
            "polish",
            "design",
            "taste",
            "generic",
            "ai slop",
            "website",
        ],
        allowed_tools: &["zbrowser", "read_file", "write_file", "edit_file", "shell_exec"],
        content: r#"# Frontend Taste & Visual Finish Gate

Build pages that look crafted by a strong product design studio — never generic AI templates.

## Core Craft Rules
1. **Plain, concrete product copy:** Say what the product does and show the real interface or real data. Ban hype filler ("unleash", "revolutionize", "next-gen AI-powered synergy").
2. **One coherent design system & strict 60/30/10 color discipline:** 60% dominant background, 30% secondary surfaces/neutral text, 10% single crisp accent. Never scatter competing rainbow badges or status dots.
3. **One section per screen & clean hero pacing:** The hero occupies the first viewport cleanly with one unmistakable focal point and primary CTA — never let a second section heading awkwardly peek into the bottom edge of 1440x900.
4. **Equal left and right content edges:** Maintain consistent max-width container gutters and symmetric alignment across desktop, laptop, tablet, and mobile.
5. **Every visual renders — never an empty ground:** Never ship broken `<img>` tags (`naturalWidth === 0`), hollow placeholder boxes, unstyled empty `<canvas>`/`<svg>`, or captions dangling beneath decorative media.
6. **Quiet, purposeful micro-interactions:** Subtle hover lift (`1–2px`), crisp button press feedback, smooth focus rings, and zero distracting gimmicks (no gratuitous 3D card tilt, auto-advancing carousels, or infinite bouncing icons).

## Mandatory Real-Browser Visual Finish Gate (`zbrowser`)
Before marking any frontend build done, verify it live in Zenko's native browser:
1. Ensure faithful rendering (`full_render`) so real images and fonts load:
   `zbrowser(action="emulate", resource_policy="full_render")`
2. Navigate to the dev/preview URL (`zbrowser(action="navigate", url=...)`).
3. Run Zenko's native 4-breakpoint responsive taste gate (`1440x900`, `1024x768`, `768x1024`, `390x844`):
   `zbrowser(action="inspect", audit=true, audit_mode="taste_responsive")`
4. Fix **every** high/medium finding: horizontal overflow, broken/empty visual grounds, edge asymmetry, missing hero above the fold, WCAG contrast violations, clipped text, and dead `#` links.
5. Inspect `zbrowser(action="console", level="error")` and take a visual `zbrowser(action="screenshot")` check before shipping.
"#,
    },
    BuiltinSkillSpec {
        slug: "web-skill-forge",
        name: "Web Skill Forge (API-First Automation Builder)",
        description: "Turn any website extraction or recurring web workflow into a fast, reusable Zenko Skill + parameterized API flow (`zbrowser(action=\"flow\")` + `skill_manage`). Explore once, discover first-party JSON APIs first (DOM fallback only when needed), self-test, and reuse forever without re-browsing.",
        triggers: &[
            "scrape",
            "extract",
            "forge skill",
            "api behind",
            "automate site",
            "bulk",
            "monitor site",
            "reusable scraper",
            "derive client",
        ],
        allowed_tools: &[
            "zbrowser",
            "zsearch",
            "zcrawl",
            "web_fetch",
            "skill_manage",
            "script_block",
        ],
        content: r#"# Web Skill Forge — Explore Once, Reuse Forever

Separate **exploring a website** from **running a workflow at scale**. Never repeat brittle multi-step browser clicking for recurring tasks when a clean first-party API flow exists.

## Four-Phase Native Zenko Pipeline

### Phase 1: Clarify Scope & Schema
Identify the exact target site, input parameters (e.g. `query`, `page`, `category`), and output fields before exploring.

### Phase 2: Explore (API-First, DOM Fallback)
1. Open the target page with `zbrowser(action="open", url=...)` (use `resource_policy="text_only"` or `agent_default` while exploring to stay fast and low-RAM).
2. Perform the exact user action once (search, filter, paginate) using `@eN` refs or semantic locators (`role`/`name`/`placeholder`).
3. Inspect captured first-party API endpoints immediately via Zenko's native Flow Discoverer:
   `zbrowser(action="flow", flow_op="discover")`
4. **Priority 1 (10x faster & more stable):** If a clean first-party JSON/GraphQL endpoint returned the structured data, save it as a parameterized, credential-free flow:
   `zbrowser(action="flow", flow_op="save", name="<site-slug>", pattern="<endpoint-substring>")`
5. **Priority 2 (DOM Fallback):** If the site renders SSR/RSC without a JSON API, use `zcrawl` adaptive schema extraction or `zbrowser(action="extract", format="structured")`.

### Phase 3: Self-Test Parameterized Replay
Verify replay with at least two distinct parameter values at 0 MB browser RAM:
`zbrowser(action="flow", flow_op="replay", name="<site-slug>", params={"q": "test"})`
Pass `use_cookies=true` only when the endpoint requires the active logged-in browser session (cookies stay in memory and are never persisted inside the flow template).

### Phase 4: Package as a Reusable Skill
Persist the verified recipe (flow name, parameters, output schema, and edge-case notes) via `skill_manage(action="create", slug="<site-slug>", ...)` so future sessions execute in 1 call with zero re-exploration.
"#,
    },
    BuiltinSkillSpec {
        slug: "browser-automation-core",
        name: "Browser Automation Core (`zbrowser` Playbook)",
        description: "High-reliability, token-efficient native browser control playbook for `zbrowser`: AXTree/`@eN` snapshots, semantic locators (`role`/`name`/`placeholder`), strict occlusion recovery, live `resource_policy` switching (`text_only`/`agent_default`/`full_render`), `state` reuse, and human handoff.",
        triggers: &[
            "browser",
            "zbrowser",
            "open website",
            "click button",
            "fill form",
            "login",
            "web app",
            "automate browser",
        ],
        allowed_tools: &["zbrowser", "web_fetch", "ask_user"],
        content: r#"# Browser Automation Core (`zbrowser`)

## The Efficient Browser Loop
1. **Static pages first:** Prefer `zsearch`, `web_fetch`, or `zcrawl` when JS rendering or interaction is unnecessary.
2. **Choose the right resource policy:**
   - Use `zbrowser(action="emulate", resource_policy="text_only")` for pure scraping/navigation (lowest RAM & latency).
   - Switch to `zbrowser(action="emulate", resource_policy="full_render")` before visual `screenshot` or `taste_responsive` audits.
3. **Compact Perception:** Call `zbrowser(action="tree", axtree=true, wait_stable=true)` (or `page_agent(page_agent_op="observe")` for `*[N]` new-element deltas).
4. **Act Precisely:**
   - Target elements by `@eN` / `axN` ref OR semantic locators (`role="button", name="Sign in"`, `placeholder="Search..."`, `label="Email"`).
   - Use `fill_form` to populate multi-field forms in a single tool call.
5. **Handle Strict Click Interception Cleanly:**
   - `zbrowser(action="click")` verifies visibility, enabled state, and hit-test occlusion before clicking.
   - If a click returns `Click intercepted by <cookie-banner|modal>`, dismiss the covering element first, refresh `tree`, and retry — only pass `force: true` when intentionally overriding custom pointer layers.
6. **Persist Auth & Handoff Safely:**
   - Save reusable authenticated browser states via `zbrowser(action="state", state_op="save", name=...)`.
   - Never bypass CAPTCHAs or 2FA: switch to visible GUI (`zbrowser(action="show")`) and call `ask_user` so the human completes verification directly.
"#,
    },
    BuiltinSkillSpec {
        slug: "browser-qa-dogfood",
        name: "Browser QA & Exploratory Dogfooding",
        description: "Systematic exploratory web app QA, bug hunting, and visual regression verification using `zbrowser`: responsive taste audits, console/network error capture, baseline pixel & DOM diffs, and reproducible defect reports.",
        triggers: &[
            "qa",
            "dogfood",
            "bug hunt",
            "test web app",
            "visual regression",
            "check layout",
            "ui audit",
        ],
        allowed_tools: &["zbrowser", "read_file"],
        content: r#"# Browser QA & Exploratory Dogfooding

Systematically test a running web application like a meticulous QA engineer using native `zbrowser` diagnostics.

## Verification Checklist
1. **Baseline & Full Paint:** Switch to `zbrowser(action="emulate", resource_policy="full_render")`, navigate to each critical route, and record a visual baseline (`zbrowser(action="diff", diff_op="baseline", visual=true, name="home")`).
2. **Zero-Error Runtime Gate:**
   - `zbrowser(action="console", level="error")` — flag any uncaught JS exceptions or React/hydration errors.
   - `zbrowser(action="network")` — flag any `4xx`/`5xx` API requests or broken static assets.
3. **Multi-Viewport Layout & Taste Gate:**
   - Run `zbrowser(action="inspect", audit=true, audit_mode="taste_responsive")` across `1440 / 1024 / 768 / 390` viewports to catch overflow, broken images, low WCAG contrast, clipped text, overlapping controls, and dead links.
4. **Interactive Flow & Occlusion Probing:**
   - Exercise primary happy paths (forms, modals, tabs, keyboard `Escape`/`Tab`, error validation states) using strict click actionability — any intercepted click reveals a real z-index/overlay bug.
5. **Regression Comparison:**
   - After fixes, run `zbrowser(action="diff", diff_op="compare", visual=true, name="home")` and verify zero unexpected visual regressions.
"#,
    },
];

/// Returns Zenko's compiled-in native skills (0ms, zero filesystem I/O).
pub fn builtin_skills() -> Vec<SkillDoc> {
    BUILTIN_SKILL_SPECS
        .iter()
        .map(|spec| SkillDoc {
            slug: spec.slug.to_string(),
            name: spec.name.to_string(),
            description: spec.description.to_string(),
            content: spec.content.to_string(),
            enabled: true,
            status: SkillStatus::Active,
            author: SkillAuthor::Builtin,
            triggers: spec.triggers.iter().map(|s| (*s).to_string()).collect(),
            allowed_tools: spec.allowed_tools.iter().map(|s| (*s).to_string()).collect(),
            token_estimate: (spec.content.len() / 4).max(1),
            subfiles: Vec::new(),
            source_dir: None,
            file_path: None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_skills_have_unique_slugs_and_non_empty_specs() {
        let skills = builtin_skills();
        assert_eq!(skills.len(), 4);
        let mut slugs = std::collections::HashSet::new();
        for s in &skills {
            assert!(slugs.insert(s.slug.as_str()), "duplicate builtin slug {}", s.slug);
            assert!(!s.name.is_empty());
            assert!(!s.description.is_empty());
            assert!(s.content.len() > 200);
            assert!(s.enabled);
            assert_eq!(s.status, SkillStatus::Active);
        }
        assert!(slugs.contains("frontend-taste"));
        assert!(slugs.contains("web-skill-forge"));
        assert!(slugs.contains("browser-automation-core"));
        assert!(slugs.contains("browser-qa-dogfood"));
    }
}
