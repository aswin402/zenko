//! Pure-Rust Standalone Interactive 60/30/10 HTML + Inline SVG Diagram Generator
//! & Compact Mermaid Summary Fallback (zero Node.js, zero CDN dependencies, zero hardcoded hex).

use super::layout::{ComputedLayout, Point2D};
use zenko_core::{
    DiagramEdgeKind, DiagramIr, DiagramKind, DiagramLayoutDirection, DiagramNodeKind,
    DiagramValidationReport, THEME_FAMILIES, ThemePresetMeta, compact_preview,
};

fn resolve_theme(theme_id: Option<&str>) -> &'static ThemePresetMeta {
    let needle = theme_id.map(str::trim).unwrap_or("");
    THEME_FAMILIES
        .iter()
        .find(|t| t.id.eq_ignore_ascii_case(needle))
        .unwrap_or(&THEME_FAMILIES[0])
}

fn escape_xml(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 8);
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

/// Safely serializes JSON for `<script type="application/json">` preventing `</script>` breakout.
fn safe_embed_json(val: &serde_json::Value) -> String {
    serde_json::to_string(val)
        .unwrap_or_else(|_| "{}".into())
        .replace("</", "<\\/")
        .replace("<!--", "<\\!--")
}

/// Renders a standalone, zero-dependency, 60/30/10 interactive HTML+SVG diagram with:
/// - Zoom / Pan / Fit viewport controls
/// - Dark / Light 60/30/10 theme toggle sourced from `zenko_core::THEME_FAMILIES`
/// - Click-to-inspect verified `file:line` evidence drawer
/// - Guided Story / Trace step-through playback (`Prev` / `Next` / `Play`)
/// - Offline SVG & PNG export
pub fn render_interactive_html(
    ir: &DiagramIr,
    layout: &ComputedLayout,
    validation: &DiagramValidationReport,
    theme_id: Option<&str>,
) -> String {
    let preset = resolve_theme(theme_id);
    let dk = &preset.dark;
    let lt = &preset.light;
    let svg_markup = render_inline_svg(ir, layout);
    let embed_payload = safe_embed_json(&serde_json::json!({
        "title": ir.title,
        "subtitle": ir.subtitle,
        "kind": ir.kind.as_str(),
        "kind_label": ir.kind.label(),
        "git_commit": ir.git_commit,
        "health_score": ir.health_score,
        "width": layout.width,
        "height": layout.height,
        "nodes": ir.nodes,
        "edges": ir.edges,
        "story": ir.story,
        "validation": validation,
    }));

    let title_esc = escape_xml(&ir.title);
    let kind_esc = escape_xml(ir.kind.label());
    let commit_pill = ir
        .git_commit
        .as_deref()
        .map(|c| format!("<span class=\"pill mono\">@{}</span>", escape_xml(c)))
        .unwrap_or_default();
    let health_pill = ir
        .health_score
        .map(|s| format!("<span class=\"pill accent\">Health {s}/100</span>"))
        .unwrap_or_default();
    let gate_pill = match validation.passed {
        true => format!(
            "<span class=\"pill\">4/4 Gates · {} verified refs</span>",
            validation.verified_evidence_count
        ),
        false => format!(
            "<span class=\"pill accent\">{} gate issue(s)</span>",
            validation.issues.len()
        ),
    };
    let story_bar_hidden = match ir.story.is_empty() {
        true => " hidden",
        false => "",
    };

    format!(
        r#"<!DOCTYPE html>
<html lang="en" data-theme="dark">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1" />
<title>{title_esc} — Zenko Archify</title>
<style>
  :root[data-theme="dark"] {{
    --bg: {dk_bg};
    --surface: {dk_surface};
    --card: {dk_card};
    --border: {dk_border};
    --fg: {dk_fg};
    --muted: {dk_muted};
    --accent: {dk_primary};
    --accent-fg: {dk_primary_fg};
  }}
  :root[data-theme="light"] {{
    --bg: {lt_bg};
    --surface: {lt_surface};
    --card: {lt_card};
    --border: {lt_border};
    --fg: {lt_fg};
    --muted: {lt_muted};
    --accent: {lt_primary};
    --accent-fg: {lt_primary_fg};
  }}
  * {{ box-sizing: border-box; margin: 0; padding: 0; }}
  html, body {{ width: 100%; height: 100%; overflow: hidden; background: var(--bg); color: var(--fg); font-family: ui-sans-serif, system-ui, -apple-system, sans-serif; }}
  .mono {{ font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace; }}
  .shell {{ display: grid; grid-template-rows: 54px 1fr auto; height: 100vh; width: 100vw; }}
  .topbar {{ display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 0 16px; background: var(--surface); border-bottom: 1px solid var(--border); }}
  .title-group {{ display: flex; align-items: center; gap: 10px; min-width: 0; }}
  .brand-dot {{ width: 10px; height: 10px; border-radius: 3px; background: var(--accent); flex-shrink: 0; }}
  .title-text {{ font-size: 14px; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }}
  .pills {{ display: flex; align-items: center; gap: 6px; flex-wrap: nowrap; }}
  .pill {{ font-size: 11px; padding: 3px 8px; border-radius: 999px; border: 1px solid var(--border); background: var(--card); color: var(--muted); white-space: nowrap; }}
  .pill.accent {{ border-color: var(--accent); color: var(--accent); }}
  .actions {{ display: flex; align-items: center; gap: 6px; }}
  button {{ background: var(--card); color: var(--fg); border: 1px solid var(--border); border-radius: 7px; padding: 5px 10px; font-size: 12px; cursor: pointer; transition: border-color .15s, background .15s; }}
  button:hover {{ border-color: var(--accent); }}
  button.primary {{ background: var(--accent); border-color: var(--accent); color: var(--accent-fg); }}
  .workspace {{ display: grid; grid-template-columns: 1fr 330px; min-height: 0; height: 100%; }}
  @media (max-width: 960px) {{ .workspace {{ grid-template-columns: 1fr; }} .inspector {{ display: none; }} }}
  .canvas-wrap {{ position: relative; overflow: hidden; background: var(--bg); background-image: radial-gradient(var(--border) 1px, transparent 1px); background-size: 22px 22px; cursor: grab; }}
  .canvas-wrap.dragging {{ cursor: grabbing; }}
  #viewport {{ width: 100%; height: 100%; transform-origin: 0 0; }}
  .inspector {{ background: var(--surface); border-left: 1px solid var(--border); padding: 16px; overflow-y: auto; display: flex; flex-direction: column; gap: 14px; }}
  .insp-section {{ background: var(--card); border: 1px solid var(--border); border-radius: 10px; padding: 12px; display: flex; flex-direction: column; gap: 8px; }}
  .insp-label {{ font-size: 11px; text-transform: uppercase; letter-spacing: .06em; color: var(--muted); }}
  .insp-title {{ font-size: 15px; font-weight: 600; }}
  .insp-sub {{ font-size: 12px; color: var(--muted); line-height: 1.45; }}
  .ev-item {{ font-size: 12px; padding: 6px 8px; border-radius: 6px; border: 1px solid var(--border); background: var(--surface); word-break: break-all; }}
  .rel-btn {{ text-align: left; font-size: 12px; width: 100%; }}
  .storybar {{ display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 10px 16px; background: var(--surface); border-top: 1px solid var(--border); }}
  .storybar.hidden {{ display: none; }}
  .story-copy {{ display: flex; flex-direction: column; gap: 2px; min-width: 0; }}
  .story-step-title {{ font-size: 13px; font-weight: 600; }}
  .story-step-sub {{ font-size: 12px; color: var(--muted); }}
  .story-controls {{ display: flex; align-items: center; gap: 6px; flex-shrink: 0; }}
  svg .node-card {{ cursor: pointer; transition: opacity .18s ease, stroke .18s ease; }}
  svg .node-card rect.body {{ fill: var(--card); stroke: var(--border); stroke-width: 1.4; }}
  svg .node-card.highlight rect.body, svg .node-card.selected rect.body {{ stroke: var(--accent); stroke-width: 2.2; }}
  svg .node-card.dimmed {{ opacity: 0.24; }}
  svg .group-box rect {{ fill: var(--surface); fill-opacity: 0.55; stroke: var(--border); stroke-width: 1.2; stroke-dasharray: 5 4; }}
  svg .group-box.accent rect {{ stroke: var(--accent); stroke-opacity: 0.55; }}
  svg .edge-group {{ cursor: pointer; transition: opacity .18s ease; }}
  svg .edge-group path {{ fill: none; stroke: var(--muted); stroke-width: 1.5; }}
  svg .edge-group.cycle path, svg .edge-group.active path {{ stroke: var(--accent); stroke-width: 2.3; }}
  svg .edge-group.dimmed {{ opacity: 0.16; }}
  svg text {{ fill: var(--fg); font-family: ui-sans-serif, system-ui, -apple-system, sans-serif; }}
  svg text.muted {{ fill: var(--muted); }}
  svg text.accent {{ fill: var(--accent); }}
</style>
</head>
<body>
<div class="shell">
  <header class="topbar">
    <div class="title-group">
      <span class="brand-dot"></span>
      <span class="title-text">{title_esc}</span>
      <div class="pills">
        <span class="pill">{kind_esc}</span>
        {commit_pill}
        {health_pill}
        {gate_pill}
      </div>
    </div>
    <div class="actions">
      <button id="btn-zoom-out" title="Zoom out">-</button>
      <button id="btn-fit" title="Fit diagram">Fit</button>
      <button id="btn-zoom-in" title="Zoom in">+</button>
      <button id="btn-theme" title="Toggle Dark/Light">Theme</button>
      <button id="btn-svg">SVG</button>
      <button id="btn-png" class="primary">PNG</button>
    </div>
  </header>

  <main class="workspace">
    <section class="canvas-wrap" id="canvas-wrap">
      <div id="viewport">{svg_markup}</div>
    </section>
    <aside class="inspector" id="inspector">
      <div class="insp-section">
        <div class="insp-label">Inspector</div>
        <div class="insp-title" id="insp-title">{title_esc}</div>
        <div class="insp-sub" id="insp-sub">Click any component or edge to inspect verified source citations and dependencies.</div>
      </div>
      <div class="insp-section" id="insp-evidence-box">
        <div class="insp-label">Verified Source Evidence</div>
        <div id="insp-evidence" class="insp-sub">No node selected yet.</div>
      </div>
      <div class="insp-section" id="insp-links-box">
        <div class="insp-label">Connections</div>
        <div id="insp-links" class="insp-sub">Select a node to inspect inbound &amp; outbound edges.</div>
      </div>
    </aside>
  </main>

  <footer class="storybar{story_bar_hidden}" id="storybar">
    <div class="story-copy">
      <div class="story-step-title" id="story-title">Guided Walkthrough</div>
      <div class="story-step-sub" id="story-summary">Step through architectural highlights.</div>
    </div>
    <div class="story-controls">
      <span class="pill mono" id="story-counter">0 / 0</span>
      <button id="story-prev">Prev</button>
      <button id="story-next" class="primary">Next</button>
      <button id="story-reset">All</button>
    </div>
  </footer>
</div>

<script id="zenko-diagram-data" type="application/json">{embed_payload}</script>
<script>
(() => {{
  const data = JSON.parse(document.getElementById('zenko-diagram-data').textContent || '{{}}');
  const wrap = document.getElementById('canvas-wrap');
  const viewport = document.getElementById('viewport');
  const svg = viewport.querySelector('svg');
  const nodesById = new Map((data.nodes || []).map(n => [n.id, n]));
  const edges = data.edges || [];
  const story = data.story || [];

  let scale = 1, tx = 20, ty = 20, dragging = false, sx = 0, sy = 0;
  function applyTransform() {{
    viewport.style.transform = `translate(${{tx}}px, ${{ty}}px) scale(${{scale}})`;
  }}
  function fit() {{
    const rect = wrap.getBoundingClientRect();
    const w = data.width || 900, h = data.height || 600;
    scale = Math.min((rect.width - 32) / w, (rect.height - 32) / h, 1.15);
    scale = Math.max(scale, 0.25);
    tx = (rect.width - w * scale) * 0.5;
    ty = (rect.height - h * scale) * 0.5;
    applyTransform();
  }}
  wrap.addEventListener('wheel', e => {{
    e.preventDefault();
    const factor = e.deltaY < 0 ? 1.1 : 0.9;
    const next = Math.min(Math.max(scale * factor, 0.2), 3.0);
    const rect = wrap.getBoundingClientRect();
    const mx = e.clientX - rect.left, my = e.clientY - rect.top;
    tx = mx - (mx - tx) * (next / scale);
    ty = my - (my - ty) * (next / scale);
    scale = next;
    applyTransform();
  }}, {{ passive: false }});
  wrap.addEventListener('mousedown', e => {{
    if (e.target.closest('.node-card') || e.target.closest('.edge-group')) return;
    dragging = true; sx = e.clientX - tx; sy = e.clientY - ty;
    wrap.classList.add('dragging');
  }});
  window.addEventListener('mousemove', e => {{
    if (!dragging) return;
    tx = e.clientX - sx; ty = e.clientY - sy;
    applyTransform();
  }});
  window.addEventListener('mouseup', () => {{ dragging = false; wrap.classList.remove('dragging'); }});

  document.getElementById('btn-zoom-in').onclick = () => {{ scale = Math.min(scale * 1.18, 3.0); applyTransform(); }};
  document.getElementById('btn-zoom-out').onclick = () => {{ scale = Math.max(scale * 0.85, 0.2); applyTransform(); }};
  document.getElementById('btn-fit').onclick = fit;
  document.getElementById('btn-theme').onclick = () => {{
    const root = document.documentElement;
    root.dataset.theme = root.dataset.theme === 'dark' ? 'light' : 'dark';
  }};

  function selectNode(id) {{
    const n = nodesById.get(id);
    if (!n) return;
    svg.querySelectorAll('.node-card').forEach(el => el.classList.toggle('selected', el.dataset.id === id));
    document.getElementById('insp-title').textContent = n.label;
    document.getElementById('insp-sub').textContent = [n.kind, n.subtitle, n.metrics_badge].filter(Boolean).join(' · ') || n.id;

    const evWrap = document.getElementById('insp-evidence');
    evWrap.innerHTML = '';
    const evs = n.evidence || [];
    if (!evs.length) {{
      evWrap.textContent = 'No source file citations attached.';
    }} else {{
      evs.forEach(ev => {{
        const div = document.createElement('div');
        div.className = 'ev-item mono';
        div.textContent = `${{ev.file}}:${{ev.line}}${{ev.symbol ? ' (' + ev.symbol + ')' : ''}}`;
        evWrap.appendChild(div);
      }});
    }}

    const linkWrap = document.getElementById('insp-links');
    linkWrap.innerHTML = '';
    const inbound = edges.filter(e => e.to === id);
    const outbound = edges.filter(e => e.from === id);
    if (!inbound.length && !outbound.length) {{
      linkWrap.textContent = 'No direct edges.';
    }} else {{
      outbound.forEach(e => {{
        const b = document.createElement('button');
        b.className = 'rel-btn mono';
        b.textContent = `→ ${{e.to}}${{e.label ? ' (' + e.label + ')' : ''}}`;
        b.onclick = () => selectNode(e.to);
        linkWrap.appendChild(b);
      }});
      inbound.forEach(e => {{
        const b = document.createElement('button');
        b.className = 'rel-btn mono';
        b.textContent = `← ${{e.from}}${{e.label ? ' (' + e.label + ')' : ''}}`;
        b.onclick = () => selectNode(e.from);
        linkWrap.appendChild(b);
      }});
    }}
  }}

  svg.querySelectorAll('.node-card').forEach(el => {{
    el.addEventListener('click', () => selectNode(el.dataset.id));
  }});

  let storyIdx = -1;
  function applyStory(idx) {{
    storyIdx = idx;
    const counter = document.getElementById('story-counter');
    if (idx < 0 || idx >= story.length) {{
      counter.textContent = `All (${{story.length}})`;
      document.getElementById('story-title').textContent = data.title || 'Full Diagram';
      document.getElementById('story-summary').textContent = data.subtitle || 'Showing all components and dependencies.';
      svg.querySelectorAll('.node-card').forEach(el => el.classList.remove('dimmed', 'selected'));
      svg.querySelectorAll('.edge-group').forEach(el => el.classList.remove('dimmed', 'active'));
      return;
    }}
    const step = story[idx];
    counter.textContent = `${{idx + 1}} / ${{story.length}}`;
    document.getElementById('story-title').textContent = step.title;
    document.getElementById('story-summary').textContent = step.summary;
    const activeNodes = new Set(step.active_nodes || []);
    const activeEdges = new Set((step.active_edges || []).map(String));
    svg.querySelectorAll('.node-card').forEach(el => {{
      const on = activeNodes.size === 0 || activeNodes.has(el.dataset.id);
      el.classList.toggle('dimmed', !on);
      el.classList.toggle('selected', activeNodes.has(el.dataset.id));
    }});
    svg.querySelectorAll('.edge-group').forEach(el => {{
      const on = activeEdges.has(el.dataset.idx);
      el.classList.toggle('active', on);
      el.classList.toggle('dimmed', activeEdges.size > 0 && !on);
    }});
  }}
  if (story.length) {{
    document.getElementById('story-prev').onclick = () => applyStory(storyIdx <= 0 ? story.length - 1 : storyIdx - 1);
    document.getElementById('story-next').onclick = () => applyStory((storyIdx + 1) % story.length);
    document.getElementById('story-reset').onclick = () => applyStory(-1);
    applyStory(-1);
  }}

  function serializeStandaloneSvg() {{
    const clone = svg.cloneNode(true);
    const cs = getComputedStyle(document.documentElement);
    const style = document.createElementNS('http://www.w3.org/2000/svg', 'style');
    style.textContent = `
      svg {{ background: ${{cs.getPropertyValue('--bg')}}; font-family: sans-serif; }}
      .node-card rect.body {{ fill: ${{cs.getPropertyValue('--card')}}; stroke: ${{cs.getPropertyValue('--border')}}; stroke-width: 1.4; }}
      .node-card.highlight rect.body {{ stroke: ${{cs.getPropertyValue('--accent')}}; stroke-width: 2.2; }}
      .group-box rect {{ fill: ${{cs.getPropertyValue('--surface')}}; stroke: ${{cs.getPropertyValue('--border')}}; stroke-dasharray: 5 4; }}
      .edge-group path {{ fill: none; stroke: ${{cs.getPropertyValue('--muted')}}; stroke-width: 1.5; }}
      .edge-group.cycle path {{ stroke: ${{cs.getPropertyValue('--accent')}}; stroke-width: 2.2; }}
      text {{ fill: ${{cs.getPropertyValue('--fg')}}; }}
      text.muted {{ fill: ${{cs.getPropertyValue('--muted')}}; }}
      text.accent {{ fill: ${{cs.getPropertyValue('--accent')}}; }}
    `;
    clone.insertBefore(style, clone.firstChild);
    return new XMLSerializer().serializeToString(clone);
  }}
  document.getElementById('btn-svg').onclick = () => {{
    const blob = new Blob([serializeStandaloneSvg()], {{ type: 'image/svg+xml;charset=utf-8' }});
    const a = document.createElement('a');
    a.href = URL.createObjectURL(blob);
    a.download = `${{(data.title || 'diagram').toLowerCase().replace(/[^a-z0-9]+/g, '-')}}.svg`;
    a.click();
  }};
  document.getElementById('btn-png').onclick = () => {{
    const img = new Image();
    const url = URL.createObjectURL(new Blob([serializeStandaloneSvg()], {{ type: 'image/svg+xml;charset=utf-8' }}));
    img.onload = () => {{
      const c = document.createElement('canvas');
      c.width = (data.width || 900) * 2;
      c.height = (data.height || 600) * 2;
      const ctx = c.getContext('2d');
      ctx.scale(2, 2);
      ctx.drawImage(img, 0, 0);
      URL.revokeObjectURL(url);
      const a = document.createElement('a');
      a.href = c.toDataURL('image/png');
      a.download = `${{(data.title || 'diagram').toLowerCase().replace(/[^a-z0-9]+/g, '-')}}.png`;
      a.click();
    }};
    img.src = url;
  }};
  window.addEventListener('resize', fit);
  fit();
}})();
</script>
</body>
</html>
"#,
        dk_bg = dk.bg,
        dk_surface = dk.surface,
        dk_card = dk.card,
        dk_border = dk.border,
        dk_fg = dk.fg,
        dk_muted = dk.muted,
        dk_primary = dk.primary,
        dk_primary_fg = dk.primary_fg,
        lt_bg = lt.bg,
        lt_surface = lt.surface,
        lt_card = lt.card,
        lt_border = lt.border,
        lt_fg = lt.fg,
        lt_muted = lt.muted,
        lt_primary = lt.primary,
        lt_primary_fg = lt.primary_fg,
    )
}

fn render_inline_svg(ir: &DiagramIr, layout: &ComputedLayout) -> String {
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {:.1} {:.1}\" width=\"{:.1}\" height=\"{:.1}\">\n\
         <defs>\n\
           <marker id=\"arrow-muted\" viewBox=\"0 0 10 10\" refX=\"9\" refY=\"5\" markerWidth=\"6\" markerHeight=\"6\" orient=\"auto-start-reverse\">\n\
             <path d=\"M 0 1 L 10 5 L 0 9 z\" fill=\"var(--muted)\" />\n\
           </marker>\n\
           <marker id=\"arrow-accent\" viewBox=\"0 0 10 10\" refX=\"9\" refY=\"5\" markerWidth=\"6\" markerHeight=\"6\" orient=\"auto-start-reverse\">\n\
             <path d=\"M 0 1 L 10 5 L 0 9 z\" fill=\"var(--accent)\" />\n\
           </marker>\n\
         </defs>\n",
        layout.width, layout.height, layout.width, layout.height
    );

    // 1. Groups backdrop layer
    for g in &layout.groups {
        let cls = match g.accent {
            true => "group-box accent",
            false => "group-box",
        };
        svg.push_str(&format!(
            "<g class=\"{cls}\" data-group=\"{}\">\n\
               <rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"12\" />\n\
               <text x=\"{:.1}\" y=\"{:.1}\" font-size=\"12\" font-weight=\"600\" class=\"muted\">{}</text>\n\
             </g>\n",
            escape_xml(&g.id),
            g.x,
            g.y,
            g.width,
            g.height,
            g.x + 14.0,
            g.y + 22.0,
            escape_xml(&compact_preview(&g.label, 42)),
        ));
    }

    // 2. Sequence lifelines or Timeline central spine
    for ll in &layout.lifelines {
        svg.push_str(&format!(
            "<line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"var(--border)\" stroke-width=\"1.4\" stroke-dasharray=\"5 5\" />\n",
            ll.x, ll.y_start, ll.x, ll.y_end
        ));
    }
    if let Some(spine_y) = layout.timeline_spine_y {
        svg.push_str(&format!(
            "<line x1=\"36\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"var(--border)\" stroke-width=\"2\" />\n",
            spine_y,
            (layout.width - 36.0).max(120.0),
            spine_y
        ));
        for node in layout.nodes.values() {
            let cy = match node.y < spine_y {
                true => node.y + node.height,
                false => node.y,
            };
            svg.push_str(&format!(
                "<line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"var(--border)\" stroke-width=\"1.2\" />\n\
                 <circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"5\" fill=\"var(--accent)\" />\n",
                node.cx(),
                cy,
                node.cx(),
                spine_y,
                node.cx(),
                spine_y
            ));
        }
    }

    // 3. Edges layer
    for re in &layout.edges {
        let Some(edge) = ir.edges.get(re.index) else {
            continue;
        };
        let is_accent = edge.is_cycle || re.is_back_edge;
        let cls = match is_accent {
            true => "edge-group cycle",
            false => "edge-group",
        };
        let dash = match edge.dashed || matches!(edge.kind, DiagramEdgeKind::Async | DiagramEdgeKind::SequenceReturn) {
            true => " stroke-dasharray=\"5 4\"",
            false => "",
        };
        let marker = match is_accent {
            true => "url(#arrow-accent)",
            false => "url(#arrow-muted)",
        };
        let path_d = build_svg_polyline_path(&re.points);
        svg.push_str(&format!(
            "<g class=\"{cls}\" data-idx=\"{}\">\n\
               <path d=\"{path_d}\"{dash} marker-end=\"{marker}\" />\n",
            re.index
        ));
        if let Some(ref lbl) = edge.label
            && !lbl.trim().is_empty()
        {
            svg.push_str(&format!(
                "  <text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"10.5\" class=\"{}\">{}</text>\n",
                re.label_pos.x,
                re.label_pos.y,
                if is_accent { "accent" } else { "muted" },
                escape_xml(&compact_preview(lbl, 28))
            ));
        }
        svg.push_str("</g>\n");
    }

    // 4. Nodes layer
    for n in &ir.nodes {
        let Some(pos) = layout.nodes.get(&n.id) else {
            continue;
        };
        let cls = match n.highlight {
            true => "node-card highlight",
            false => "node-card",
        };
        let rx = match n.kind {
            DiagramNodeKind::Actor | DiagramNodeKind::Milestone => 18,
            DiagramNodeKind::Decision => 4,
            DiagramNodeKind::Database => 12,
            _ => 9,
        };
        let kind_tag = n.kind.as_str().to_ascii_uppercase();
        let label_clean = escape_xml(&compact_preview(&n.label, 30));
        let sub_clean = n
            .subtitle
            .as_deref()
            .map(|s| escape_xml(&compact_preview(s, 34)))
            .unwrap_or_default();
        let badge_clean = n
            .metrics_badge
            .as_deref()
            .map(|b| escape_xml(&compact_preview(b, 26)))
            .unwrap_or_default();

        svg.push_str(&format!(
            "<g class=\"{cls}\" data-id=\"{}\">\n\
               <rect class=\"body\" x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{rx}\" />\n\
               <text x=\"{:.1}\" y=\"{:.1}\" font-size=\"9.5\" letter-spacing=\"0.6\" class=\"{}\">{kind_tag}</text>\n\
               <text x=\"{:.1}\" y=\"{:.1}\" font-size=\"13\" font-weight=\"600\">{label_clean}</text>\n",
            escape_xml(&n.id),
            pos.x,
            pos.y,
            pos.width,
            pos.height,
            pos.x + 12.0,
            pos.y + 18.0,
            if n.highlight { "accent" } else { "muted" },
            pos.x + 12.0,
            pos.y + 37.0,
        ));
        if !sub_clean.is_empty() {
            svg.push_str(&format!(
                "  <text x=\"{:.1}\" y=\"{:.1}\" font-size=\"11\" class=\"muted\">{sub_clean}</text>\n",
                pos.x + 12.0,
                pos.y + 54.0,
            ));
        }
        if !badge_clean.is_empty() {
            let by = match sub_clean.is_empty() {
                true => pos.y + 56.0,
                false => pos.y + 72.0,
            };
            svg.push_str(&format!(
                "  <text x=\"{:.1}\" y=\"{:.1}\" font-size=\"10\" class=\"accent\">{badge_clean}</text>\n",
                pos.x + 12.0,
                by,
            ));
        }
        svg.push_str("</g>\n");
    }

    svg.push_str("</svg>\n");
    svg
}

fn build_svg_polyline_path(points: &[Point2D]) -> String {
    let mut out = String::new();
    for (idx, p) in points.iter().enumerate() {
        if idx == 0 {
            out.push_str(&format!("M {:.1} {:.1}", p.x, p.y));
        } else {
            out.push_str(&format!(" L {:.1} {:.1}", p.x, p.y));
        }
    }
    out
}

/// Renders a concise fenced Mermaid textual fallback so chat/terminal consumers see the topology immediately.
pub fn render_mermaid_summary(ir: &DiagramIr) -> String {
    let mut out = String::from("```mermaid\n");
    match ir.kind {
        DiagramKind::Sequence => {
            out.push_str("sequenceDiagram\n");
            for n in ir.nodes.iter().take(16) {
                out.push_str(&format!(
                    "    participant {} as {}\n",
                    mermaid_id(&n.id),
                    mermaid_label(&n.label)
                ));
            }
            for e in ir.edges.iter().take(28) {
                let arrow = match e.dashed || e.kind == DiagramEdgeKind::SequenceReturn {
                    true => "-->>",
                    false => "->>",
                };
                let lbl = e.label.as_deref().unwrap_or("call");
                out.push_str(&format!(
                    "    {}{}{}: {}\n",
                    mermaid_id(&e.from),
                    arrow,
                    mermaid_id(&e.to),
                    mermaid_label(lbl)
                ));
            }
        }
        DiagramKind::Lifecycle => {
            out.push_str("stateDiagram-v2\n");
            for e in ir.edges.iter().take(28) {
                let lbl = e
                    .label
                    .as_deref()
                    .map(|l| format!(": {}", mermaid_label(l)))
                    .unwrap_or_default();
                out.push_str(&format!(
                    "    {} --> {}{lbl}\n",
                    mermaid_id(&e.from),
                    mermaid_id(&e.to)
                ));
            }
        }
        _ => {
            let dir = match ir.direction {
                DiagramLayoutDirection::TopDown => "TD",
                DiagramLayoutDirection::LeftRight => "LR",
            };
            out.push_str(&format!("flowchart {dir}\n"));
            for n in ir.nodes.iter().take(24) {
                out.push_str(&format!(
                    "    {}[\"{}\"]\n",
                    mermaid_id(&n.id),
                    mermaid_label(&n.label)
                ));
            }
            for e in ir.edges.iter().take(36) {
                let arrow = match e.dashed {
                    true => "-.->",
                    false => "-->",
                };
                match e.label.as_deref().filter(|s| !s.trim().is_empty()) {
                    Some(lbl) => out.push_str(&format!(
                        "    {} {arrow}|\"{}\"| {}\n",
                        mermaid_id(&e.from),
                        mermaid_label(lbl),
                        mermaid_id(&e.to)
                    )),
                    None => out.push_str(&format!(
                        "    {} {arrow} {}\n",
                        mermaid_id(&e.from),
                        mermaid_id(&e.to)
                    )),
                }
            }
        }
    }
    out.push_str("```");
    out
}

fn mermaid_id(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch.is_ascii_alphanumeric() || ch == '_' {
            true => out.push(ch),
            false => out.push('_'),
        }
    }
    if out.is_empty() || out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        format!("n_{out}")
    } else {
        out
    }
}

fn mermaid_label(raw: &str) -> String {
    compact_preview(&raw.replace('"', "'").replace('\n', " "), 40)
}
