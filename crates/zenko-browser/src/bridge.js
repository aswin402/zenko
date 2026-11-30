(() => {
  if (window.__zbrowser && window.__zbrowser.__v === 5) return;

  const MAX_RING = 60;
  const NOISE_TOKENS = [
    'cookie', 'consent', 'banner', 'sidebar', 'breadcrumb', 'newsletter',
    'subscribe', 'social-share', 'advert', 'ad-slot', 'popup', 'skip-link',
  ];
  const SKIP_TAGS = new Set([
    'SCRIPT', 'STYLE', 'NOSCRIPT', 'SVG', 'TEMPLATE', 'LINK', 'META', 'HEAD',
  ]);
  const INTERACTIVE_TAGS = new Set([
    'A', 'BUTTON', 'INPUT', 'TEXTAREA', 'SELECT', 'OPTION', 'SUMMARY', 'DETAILS',
  ]);
  const INTERACTIVE_ROLES = new Set([
    'button', 'link', 'textbox', 'searchbox', 'combobox', 'listbox', 'option',
    'checkbox', 'radio', 'switch', 'tab', 'menuitem', 'menuitemcheckbox',
    'menuitemradio', 'slider', 'spinbutton', 'treeitem',
  ]);
  const LANDMARK_TAGS = new Set(['H1', 'H2', 'H3', 'H4', 'H5', 'H6', 'MAIN', 'ARTICLE']);

  const netRing = [];
  const consoleRing = [];
  const nodeToRef = new WeakMap();
  const refToNode = new Map();
  let nextRefSeq = 1;
  let inflight = 0;
  let lastNodes = [];
  let lastNodeMeta = [];
  let prevSnapshotMap = new Map();

  function getStableRef(el) {
    if (!el) return '';
    const existing = nodeToRef.get(el);
    if (existing) {
      refToNode.set(existing, el);
      return existing;
    }
    const id = 'e' + String(nextRefSeq++);
    nodeToRef.set(el, id);
    refToNode.set(id, el);
    if (refToNode.size > 1200) {
      for (const [k, node] of refToNode.entries()) {
        if (!node || !node.isConnected) refToNode.delete(k);
        if (refToNode.size <= 800) break;
      }
    }
    return id;
  }

  function pushRing(ring, item) {
    ring.push(item);
    if (ring.length > MAX_RING) ring.shift();
  }

  function collapseSpaces(raw) {
    const s = String(raw || '');
    let out = '';
    let prevWs = false;
    for (let i = 0; i < s.length; i += 1) {
      const ch = s.charCodeAt(i);
      const isWs = ch === 32 || ch === 9 || ch === 10 || ch === 13 || ch === 12 || ch === 160;
      if (isWs) {
        if (!prevWs) {
          out += ' ';
          prevWs = true;
        }
      } else {
        out += s[i];
        prevWs = false;
      }
    }
    return out;
  }

  function collapseBlankLines(raw) {
    const lines = String(raw || '').split('\n');
    const out = [];
    let emptyRun = 0;
    for (let i = 0; i < lines.length; i += 1) {
      const trimmed = lines[i].trim();
      if (!trimmed) {
        emptyRun += 1;
        if (emptyRun <= 1) out.push('');
      } else {
        emptyRun = 0;
        out.push(trimmed);
      }
    }
    return out.join('\n').trim();
  }

  function isHeadingTag(tag) {
    return tag.length === 2 && tag[0] === 'H' && tag[1] >= '1' && tag[1] <= '6';
  }

  function cleanText(s, maxLen = 140) {
    if (!s) return '';
    const t = collapseSpaces(s).trim();
    return t.length > maxLen ? t.slice(0, maxLen - 1) + '…' : t;
  }

  function isSensitiveInput(el) {
    if (!el || !el.tagName) return false;
    const tag = el.tagName.toUpperCase();
    if (tag !== 'INPUT' && tag !== 'TEXTAREA') return false;
    const t = (el.getAttribute('type') || '').toLowerCase();
    if (t === 'password') return true;
    const ac = (el.getAttribute('autocomplete') || '').toLowerCase();
    const nm = ((el.getAttribute('name') || '') + ' ' + (el.getAttribute('id') || '')).toLowerCase();
    return ac.startsWith('cc-') || ac.includes('password') || nm.includes('passwd')
      || nm.includes('cvv') || nm.includes('cardnumber') || nm.includes('secret');
  }

  // Install lightweight fetch/XHR & console ring buffers once per document.
  try {
    const origFetch = window.fetch;
    if (typeof origFetch === 'function') {
      window.fetch = function (...args) {
        const req = args[0];
        const init = args[1] || {};
        const url = typeof req === 'string' ? req : (req && req.url ? req.url : '');
        const method = (init.method || (req && req.method) || 'GET').toUpperCase();
        const t0 = performance.now();
        inflight += 1;
        return origFetch.apply(this, args).then(
          (res) => {
            inflight = Math.max(0, inflight - 1);
            const rawCt = res.headers.get('content-type') || '';
            const contentLen = Number(res.headers.get('content-length') || 0);
            const entry = {
              kind: 'fetch',
              method,
              url: cleanText(url, 220),
              status: res.status,
              ok: res.ok,
              ms: Math.round(performance.now() - t0),
              ts: Date.now(),
              ct: cleanText(rawCt, 60),
              mime: cleanText(rawCt.split(';')[0] || '', 60),
              size: Number.isFinite(contentLen) && contentLen > 0 ? contentLen : -1,
              preview: '',
            };
            pushRing(netRing, entry);
            try {
              const ct = rawCt.toLowerCase();
              if (ct.includes('json') || ct.includes('text/plain')) {
                res.clone().text().then((txt) => {
                  if (entry.size < 0) entry.size = txt.length;
                  entry.preview = cleanText(txt, 240);
                }).catch(() => {});
              }
            } catch (_) {}
            return res;
          },
          (err) => {
            inflight = Math.max(0, inflight - 1);
            pushRing(netRing, {
              kind: 'fetch',
              method,
              url: cleanText(url, 220),
              status: 0,
              ok: false,
              ms: Math.round(performance.now() - t0),
              ts: Date.now(),
              mime: '',
              size: 0,
              error: cleanText(err && err.message ? err.message : String(err), 140),
            });
            throw err;
          }
        );
      };
    }
  } catch (_) {}

  try {
    const origOpen = XMLHttpRequest.prototype.open;
    const origSend = XMLHttpRequest.prototype.send;
    XMLHttpRequest.prototype.open = function (method, url, ...rest) {
      this.__zbMeta = { method: String(method || 'GET').toUpperCase(), url: String(url || '') };
      return origOpen.call(this, method, url, ...rest);
    };
    XMLHttpRequest.prototype.send = function (...args) {
      const meta = this.__zbMeta || { method: 'GET', url: '' };
      const t0 = performance.now();
      inflight += 1;
      const finish = (errMsg) => {
        inflight = Math.max(0, inflight - 1);
        let preview = '';
        let size = -1;
        let rawCt = '';
        try {
          rawCt = this.getResponseHeader ? (this.getResponseHeader('content-type') || '') : '';
          if (typeof this.responseText === 'string' && this.responseText.length > 0) {
            size = this.responseText.length;
            preview = cleanText(this.responseText, 240);
          }
        } catch (_) {}
        pushRing(netRing, {
          kind: 'xhr',
          method: meta.method,
          url: cleanText(meta.url, 220),
          status: this.status || 0,
          ok: this.status >= 200 && this.status < 400,
          ms: Math.round(performance.now() - t0),
          ts: Date.now(),
          ct: cleanText(rawCt, 60),
          mime: cleanText(rawCt.split(';')[0] || '', 60),
          size,
          preview,
          error: errMsg || '',
        });
      };
      this.addEventListener('load', () => finish(''), { once: true });
      this.addEventListener('error', () => finish('network error'), { once: true });
      this.addEventListener('abort', () => finish('aborted'), { once: true });
      return origSend.apply(this, args);
    };
  } catch (_) {}

  try {
    for (const lvl of ['error', 'warn', 'log']) {
      const orig = console[lvl];
      if (typeof orig === 'function') {
        console[lvl] = function (...args) {
          const msg = args.map((a) => {
            if (typeof a === 'string') return a;
            try { return JSON.stringify(a); } catch (_) { return String(a); }
          }).join(' ');
          pushRing(consoleRing, { level: lvl, text: cleanText(msg, 300), ts: Date.now() });
          return orig.apply(this, args);
        };
      }
    }
    window.addEventListener('error', (ev) => {
      pushRing(consoleRing, {
        level: 'error',
        text: cleanText(ev.message || 'Uncaught error', 300),
        ts: Date.now(),
      });
    });
    window.addEventListener('unhandledrejection', (ev) => {
      pushRing(consoleRing, {
        level: 'error',
        text: cleanText('UnhandledRejection: ' + String(ev.reason || ''), 300),
        ts: Date.now(),
      });
    });
  } catch (_) {}

  function isVisible(el, viewportOnly) {
    if (!el || el.nodeType !== 1) return false;
    if (el.hidden || el.getAttribute('aria-hidden') === 'true') return false;
    const style = window.getComputedStyle(el);
    if (!style || style.display === 'none' || style.visibility === 'hidden' || parseFloat(style.opacity || '1') === 0) {
      return false;
    }
    const rect = el.getBoundingClientRect();
    if (rect.width < 2 || rect.height < 2) return false;
    if (viewportOnly) {
      const vw = window.innerWidth || 1280;
      const vh = window.innerHeight || 840;
      if (rect.bottom < 0 || rect.top > vh || rect.right < 0 || rect.left > vw) return false;
    }
    return true;
  }

  function elementRole(el) {
    const aria = (el.getAttribute('role') || '').trim().toLowerCase();
    if (aria) return aria;
    const tag = el.tagName.toUpperCase();
    if (tag === 'A' && el.hasAttribute('href')) return 'link';
    if (tag === 'BUTTON') return 'button';
    if (tag === 'TEXTAREA') return 'textbox';
    if (tag === 'SELECT') return 'combobox';
    if (tag === 'INPUT') {
      const t = (el.getAttribute('type') || 'text').toLowerCase();
      if (t === 'checkbox') return 'checkbox';
      if (t === 'radio') return 'radio';
      if (t === 'submit' || t === 'button' || t === 'reset') return 'button';
      if (t === 'search') return 'searchbox';
      return 'input[' + t + ']';
    }
    if (LANDMARK_TAGS.has(tag)) return tag.toLowerCase();
    return tag.toLowerCase();
  }

  function elementLabel(el) {
    const ariaLabel = el.getAttribute('aria-label');
    if (ariaLabel && ariaLabel.trim()) return cleanText(ariaLabel, 110);
    const labelledBy = el.getAttribute('aria-labelledby');
    if (labelledBy) {
      const parts = collapseSpaces(labelledBy).trim().split(' ').map((id) => {
        const ref = id ? document.getElementById(id) : null;
        return ref ? ref.innerText || ref.textContent || '' : '';
      }).join(' ');
      if (parts.trim()) return cleanText(parts, 110);
    }
    if (el.id) {
      const lbl = document.querySelector('label[for="' + CSS.escape(el.id) + '"]');
      if (lbl && lbl.textContent) return cleanText(lbl.textContent, 110);
    }
    const ph = el.getAttribute('placeholder');
    if (ph && ph.trim()) return cleanText(ph, 110);
    const alt = el.getAttribute('alt') || el.getAttribute('title');
    if (alt && alt.trim()) return cleanText(alt, 110);
    const txt = (el.innerText || el.textContent || '').trim();
    if (txt) return cleanText(txt, 110);
    return cleanText(el.getAttribute('name') || '', 80);
  }

  function isInteractive(el) {
    const tag = el.tagName.toUpperCase();
    if (INTERACTIVE_TAGS.has(tag)) {
      if (tag === 'A' && !el.hasAttribute('href') && !el.onclick) return false;
      return true;
    }
    const role = (el.getAttribute('role') || '').trim().toLowerCase();
    if (INTERACTIVE_ROLES.has(role)) return true;
    if (el.isContentEditable) return true;
    const ti = el.getAttribute('tabindex');
    if (ti !== null && parseInt(ti, 10) >= 0) return true;
    if (typeof el.onclick === 'function' || el.hasAttribute('onclick')) return true;
    return false;
  }

  function walkDom(root, out, viewportOnly, maxNodes) {
    if (!root || out.length >= maxNodes) return;
    const stack = [root];
    while (stack.length > 0 && out.length < maxNodes) {
      const node = stack.pop();
      if (!node) continue;
      if (node.nodeType === 1) {
        const tag = node.tagName.toUpperCase();
        if (SKIP_TAGS.has(tag)) continue;
        if (node.id && node.id.startsWith('__zbrowser_')) continue;

        const interactive = isInteractive(node);
        const heading = LANDMARK_TAGS.has(tag) && tag.startsWith('H');
        if ((interactive || heading) && isVisible(node, viewportOnly)) {
          const role = elementRole(node);
          const label = elementLabel(node);
          if (interactive || label) {
            out.push({ el: node, role, label, interactive });
          }
        }
        // Pierce open Shadow DOM
        if (node.shadowRoot) {
          stack.push(node.shadowRoot);
        }
        // Pierce same-origin iframes safely
        if (tag === 'IFRAME') {
          try {
            if (node.contentDocument && node.contentDocument.body) {
              stack.push(node.contentDocument.body);
            }
          } catch (_) {}
        }
      }
      const children = node.children || node.childNodes;
      if (children) {
        for (let i = children.length - 1; i >= 0; i -= 1) {
          if (children[i].nodeType === 1) stack.push(children[i]);
        }
      }
    }
  }

  function describeNode(item, idx) {
    const el = item.el;
    const refId = getStableRef(el);
    const bits = ['[' + idx + '] @' + refId + ' ' + item.role];
    if (item.label) bits.push('"' + item.label + '"');
    const tag = el.tagName.toUpperCase();
    if (tag === 'INPUT' || tag === 'TEXTAREA') {
      const val = isSensitiveInput(el) ? '[MASKED]' : cleanText(el.value || '', 60);
      if (val) bits.push('val="' + val + '"');
      if (el.checked) bits.push('(checked)');
    } else if (tag === 'SELECT') {
      const opt = el.options && el.selectedIndex >= 0 ? el.options[el.selectedIndex] : null;
      if (opt) bits.push('selected="' + cleanText(opt.text, 50) + '"');
    } else if (tag === 'A') {
      const href = el.getAttribute('href') || '';
      if (href && !href.startsWith('javascript:')) {
        bits.push('href="' + cleanText(href, 90) + '"');
      }
    }
    if (el.disabled || el.getAttribute('aria-disabled') === 'true') bits.push('(disabled)');
    if (el.getAttribute('aria-selected') === 'true') bits.push('(selected)');
    if (el.getAttribute('aria-expanded') === 'true') bits.push('(expanded)');
    return bits.join(' ');
  }

  function snapshotTree(opts = {}) {
    const diff = Boolean(opts.diff);
    const query = (opts.query || '').trim().toLowerCase();
    const roleFilter = (opts.role || '').trim().toLowerCase();
    const viewportOnly = Boolean(opts.viewportOnly);
    const maxChars = Math.max(800, Math.min(24000, opts.maxChars || 9000));

    const found = [];
    walkDom(document.body || document.documentElement, found, viewportOnly, 320);
    lastNodes = found.map((f) => f.el);
    lastNodeMeta = found.map((f) => ({ interactive: f.interactive, role: f.role }));

    const newMap = new Map();
    const lines = [];
    const added = [];
    const changed = [];

    for (let i = 0; i < found.length; i += 1) {
      const line = describeNode(found[i], i);
      const sig = found[i].role + '|' + found[i].label;
      newMap.set(sig + '#' + i, line);

      if (roleFilter && !found[i].role.includes(roleFilter)) continue;
      if (query && !line.toLowerCase().includes(query)) continue;
      lines.push(line);

      if (diff) {
        const prev = prevSnapshotMap.get(sig + '#' + i);
        if (!prev) added.push('+ ' + line);
        else if (prev !== line) changed.push('~ ' + line);
      }
    }

    const removed = [];
    if (diff) {
      for (const [k, oldLine] of prevSnapshotMap.entries()) {
        if (!newMap.has(k)) removed.push('- ' + oldLine);
      }
    }
    prevSnapshotMap = newMap;

    const header = 'URL: ' + location.href + '\nTitle: ' + cleanText(document.title || '', 120)
      + '\nElements: ' + found.length + ' visible (' + lines.length + ' shown)\n';

    let body = '';
    if (diff) {
      const parts = [];
      if (added.length) parts.push('Added:\n' + added.slice(0, 40).join('\n'));
      if (changed.length) parts.push('Changed:\n' + changed.slice(0, 30).join('\n'));
      if (removed.length) parts.push('Removed:\n' + removed.slice(0, 25).join('\n'));
      body = parts.length ? parts.join('\n\n') : '(no visible UI changes since last snapshot)';
    } else {
      body = lines.join('\n');
    }

    let text = header + '\n' + body;
    if (text.length > maxChars) {
      text = text.slice(0, maxChars - 24) + '\n…[truncated at max_chars]';
    }
    return {
      url: location.href,
      title: document.title || '',
      total: found.length,
      shown: lines.length,
      text,
      inflight,
    };
  }

  function resolveElement(target) {
    if (!target) return null;
    if (target.ref) {
      let key = String(target.ref).trim();
      while (key.startsWith('@')) key = key.slice(1);
      const byRef = refToNode.get(key);
      if (byRef && byRef.isConnected) return byRef;
    }
    if (typeof target.index === 'number' && target.index >= 0 && target.index < lastNodes.length) {
      const el = lastNodes[target.index];
      if (el && el.isConnected) return el;
    }
    if (target.selector) {
      const el = document.querySelector(target.selector);
      if (el) return el;
    }
    if (target.text) {
      const want = String(target.text).trim().toLowerCase();
      if (!lastNodes.length) snapshotTree({ maxChars: 2000 });
      for (const el of lastNodes) {
        if (elementLabel(el).toLowerCase().includes(want)) return el;
      }
    }
    if (target.label) {
      const want = String(target.label).trim().toLowerCase();
      if (!lastNodes.length) snapshotTree({ maxChars: 2000 });
      for (const el of lastNodes) {
        if (elementLabel(el).toLowerCase().includes(want)) return el;
      }
    }
    return null;
  }

  function pulseHighlight(el, gui) {
    if (!gui || !el) return;
    try {
      const rect = el.getBoundingClientRect();
      const ring = document.createElement('div');
      ring.id = '__zbrowser_pulse';
      ring.style.cssText = 'position:fixed;pointer-events:none;z-index:2147483647;'
        + 'border:2px solid #ea5829;border-radius:6px;box-shadow:0 0 0 4px rgba(234,88,41,0.22);'
        + 'transition:opacity 320ms ease;left:' + Math.max(0, rect.left - 3) + 'px;'
        + 'top:' + Math.max(0, rect.top - 3) + 'px;width:' + (rect.width + 6) + 'px;'
        + 'height:' + (rect.height + 6) + 'px;';
      document.documentElement.appendChild(ring);
      setTimeout(() => { ring.style.opacity = '0'; }, 280);
      setTimeout(() => { ring.remove(); }, 620);
    } catch (_) {}
  }

  let bannerTimer = null;

  function ensureInViewport(el) {
    if (!el || typeof el.getBoundingClientRect !== 'function') return;
    const r = el.getBoundingClientRect();
    const vw = window.innerWidth || 1280;
    const vh = window.innerHeight || 840;
    const alreadyVisible = r.top >= 0 && r.left >= 0 && r.bottom <= vh && r.right <= vw;
    if (!alreadyVisible) {
      try { el.scrollIntoView({ block: 'nearest', inline: 'nearest', behavior: 'instant' }); } catch (_) {}
    }
  }

  function hideBanner() {
    if (bannerTimer) {
      clearTimeout(bannerTimer);
      bannerTimer = null;
    }
    const existing = document.getElementById('__zbrowser_banner');
    if (existing) existing.remove();
  }

  function showBanner(gui, statusText) {
    const id = '__zbrowser_banner';
    const existing = document.getElementById(id);
    if (!gui) {
      hideBanner();
      return;
    }
    if (bannerTimer) {
      clearTimeout(bannerTimer);
      bannerTimer = null;
    }
    const el = existing || document.createElement('div');
    el.id = id;
    el.textContent = 'Zenko Browser · ' + (statusText || 'Live');
    el.style.cssText = 'position:fixed;top:10px;right:10px;z-index:2147483646;pointer-events:none;'
      + 'background:#0a0a0b;color:#f5f5f6;border:1px solid #ea5829;border-radius:999px;'
      + 'padding:4px 11px;font:600 11px/1.3 ui-monospace,SFMono-Regular,Menlo,monospace;'
      + 'box-shadow:0 6px 20px rgba(0,0,0,0.45);opacity:1;transition:opacity 300ms ease;';
    if (!existing && document.documentElement) document.documentElement.appendChild(el);
    bannerTimer = setTimeout(() => {
      el.style.opacity = '0';
      setTimeout(() => {
        if (el.style.opacity === '0' && el.parentNode) el.remove();
      }, 320);
    }, 2400);
  }

  function settle(ms = 220) {
    return new Promise((resolve) => setTimeout(resolve, ms));
  }

  function setNativeValue(el, value) {
    const tag = el.tagName.toUpperCase();
    const proto = tag === 'TEXTAREA'
      ? window.HTMLTextAreaElement.prototype
      : window.HTMLInputElement.prototype;
    const desc = Object.getOwnPropertyDescriptor(proto, 'value');
    if (desc && typeof desc.set === 'function') {
      desc.set.call(el, value);
    } else if (el.isContentEditable) {
      el.textContent = value;
    } else {
      el.value = value;
    }
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
  }

  async function clickAction(opts = {}) {
    const el = resolveElement(opts);
    if (!el) return { ok: false, error: 'Element not found for click target' };
    const beforeUrl = location.href;
    const label = elementLabel(el);
    ensureInViewport(el);
    pulseHighlight(el, opts.gui);
    showBanner(opts.gui, 'Click ' + cleanText(label, 28));
    try { el.focus({ preventScroll: true }); } catch (_) {}
    el.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, cancelable: true }));
    el.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true }));
    el.dispatchEvent(new PointerEvent('pointerup', { bubbles: true, cancelable: true }));
    el.dispatchEvent(new MouseEvent('mouseup', { bubbles: true, cancelable: true }));
    el.click();
    await settle(320);
    const diff = snapshotTree({ diff: true, maxChars: 3200 });
    return {
      ok: true,
      clicked: cleanText(label, 90),
      url_changed: location.href !== beforeUrl,
      url: location.href,
      title: document.title || '',
      ui_diff: diff.text,
    };
  }

  async function hoverAction(opts = {}) {
    const el = resolveElement(opts);
    if (!el) return { ok: false, error: 'Element not found for hover target' };
    const label = elementLabel(el);
    ensureInViewport(el);
    pulseHighlight(el, opts.gui);
    showBanner(opts.gui, 'Hover ' + cleanText(label, 28));
    const rect = el.getBoundingClientRect();
    const cx = Math.round(rect.left + rect.width / 2);
    const cy = Math.round(rect.top + rect.height / 2);
    const evInit = { bubbles: true, cancelable: true, clientX: cx, clientY: cy, view: window };
    el.dispatchEvent(new PointerEvent('pointerover', evInit));
    el.dispatchEvent(new PointerEvent('pointerenter', { ...evInit, bubbles: false }));
    el.dispatchEvent(new MouseEvent('mouseover', evInit));
    el.dispatchEvent(new MouseEvent('mouseenter', { ...evInit, bubbles: false }));
    el.dispatchEvent(new MouseEvent('mousemove', evInit));
    await settle(240);
    const diff = snapshotTree({ diff: true, maxChars: 3000 });
    return {
      ok: true,
      hovered: cleanText(label, 90),
      ref: getStableRef(el),
      url: location.href,
      title: document.title || '',
      ui_diff: diff.text,
    };
  }

  function tagUploadTarget(opts = {}) {
    for (const prev of document.querySelectorAll('[data-zbrowser-upload="1"]')) {
      prev.removeAttribute('data-zbrowser-upload');
    }
    let el = resolveElement(opts);
    if (!el) {
      el = document.querySelector('input[type="file"]');
    }
    if (!el) {
      return { ok: false, error: 'No file input element found on page' };
    }
    if (el.tagName.toUpperCase() === 'LABEL') {
      const targetId = el.getAttribute('for');
      const inner = (targetId ? document.getElementById(targetId) : null) || el.querySelector('input[type="file"]');
      if (inner) el = inner;
    }
    const isFileInput = el.tagName.toUpperCase() === 'INPUT'
      && (el.getAttribute('type') || '').toLowerCase() === 'file';
    if (!isFileInput) {
      const nested = el.querySelector && el.querySelector('input[type="file"]');
      if (nested) el = nested;
      else return { ok: false, error: 'Resolved target is not an <input type="file"> element' };
    }
    el.setAttribute('data-zbrowser-upload', '1');
    return {
      ok: true,
      selector: '[data-zbrowser-upload="1"]',
      label: cleanText(elementLabel(el), 80),
      ref: getStableRef(el),
    };
  }

  async function typeAction(opts = {}) {
    const el = resolveElement(opts);
    if (!el) return { ok: false, error: 'Element not found for type target' };
    const beforeUrl = location.href;
    ensureInViewport(el);
    pulseHighlight(el, opts.gui);
    showBanner(opts.gui, 'Typing');
    try { el.focus({ preventScroll: true }); } catch (_) {}
    const nextVal = opts.clear === false ? (String(el.value || '') + String(opts.text || '')) : String(opts.text || '');
    setNativeValue(el, nextVal);
    if (opts.submit) {
      el.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', code: 'Enter', keyCode: 13, bubbles: true }));
      el.dispatchEvent(new KeyboardEvent('keyup', { key: 'Enter', code: 'Enter', keyCode: 13, bubbles: true }));
      if (el.form && typeof el.form.requestSubmit === 'function') {
        try { el.form.requestSubmit(); } catch (_) {}
      }
    }
    await settle(opts.submit ? 380 : 180);
    const diff = snapshotTree({ diff: true, maxChars: 3000 });
    return {
      ok: true,
      target: cleanText(elementLabel(el), 80),
      masked: isSensitiveInput(el),
      url_changed: location.href !== beforeUrl,
      url: location.href,
      ui_diff: diff.text,
    };
  }

  async function fillFormAction(opts = {}) {
    const fields = Array.isArray(opts.fields) ? opts.fields : [];
    const filled = [];
    const missing = [];
    let lastForm = null;
    for (const f of fields) {
      const el = resolveElement(f);
      if (!el) {
        missing.push(f.ref || f.label || f.selector || String(f.index));
        continue;
      }
      el.scrollIntoView({ block: 'center', behavior: 'instant' });
      pulseHighlight(el, opts.gui);
      const tag = el.tagName.toUpperCase();
      if (tag === 'SELECT') {
        selectOnElement(el, f.value, f.label_option);
      } else if (tag === 'INPUT' && (el.type === 'checkbox' || el.type === 'radio')) {
        const raw = f.value;
        const norm = typeof raw === 'string' ? raw.trim().toLowerCase() : '';
        const elVal = String(el.value || '').trim().toLowerCase();
        const want = raw === true
          || norm === 'true'
          || norm === '1'
          || norm === 'yes'
          || norm === 'on'
          || norm === 'checked'
          || (norm.length > 0 && elVal.length > 0 && norm === elVal);
        if (el.checked !== want) el.click();
      } else {
        setNativeValue(el, String(f.value ?? ''));
      }
      if (el.form) lastForm = el.form;
      filled.push(cleanText(elementLabel(el), 60));
    }
    if (opts.submit && lastForm) {
      try {
        if (typeof lastForm.requestSubmit === 'function') lastForm.requestSubmit();
        else lastForm.submit();
      } catch (_) {}
    }
    await settle(opts.submit ? 400 : 200);
    const diff = snapshotTree({ diff: true, maxChars: 3200 });
    return {
      ok: missing.length === 0,
      filled_count: filled.length,
      filled,
      missing,
      url: location.href,
      ui_diff: diff.text,
    };
  }

  function selectOnElement(el, value, labelOpt) {
    if (!el || el.tagName.toUpperCase() !== 'SELECT') return false;
    const opts = Array.from(el.options || []);
    const match = opts.find((o) =>
      (value !== undefined && o.value === String(value))
      || (labelOpt && o.text.trim().toLowerCase().includes(String(labelOpt).toLowerCase()))
      || (value !== undefined && o.text.trim().toLowerCase() === String(value).toLowerCase())
    );
    if (!match) return false;
    el.value = match.value;
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
    return true;
  }

  async function selectAction(opts = {}) {
    const el = resolveElement(opts);
    if (!el) return { ok: false, error: 'Select element not found' };
    const ok = selectOnElement(el, opts.value, opts.label);
    if (!ok) return { ok: false, error: 'Option not found on select element' };
    await settle(200);
    const diff = snapshotTree({ diff: true, maxChars: 2800 });
    return { ok: true, value: el.value, url: location.href, ui_diff: diff.text };
  }

  function findScrollableContainer(el) {
    let cur = el;
    while (cur && cur !== document.body && cur !== document.documentElement) {
      try {
        const st = window.getComputedStyle(cur);
        const ovY = st ? st.overflowY : '';
        const isScrollableStyle = ovY === 'auto' || ovY === 'scroll' || ovY === 'overlay';
        if ((isScrollableStyle || cur.scrollHeight > cur.clientHeight + 4) && cur.scrollHeight > cur.clientHeight + 2) {
          return cur;
        }
      } catch (_) {}
      cur = cur.parentElement;
    }
    return null;
  }

  async function scrollAction(opts = {}) {
    const dir = (opts.direction || 'down').toLowerCase();
    const rawTarget = opts.ref || opts.index !== undefined || opts.selector ? resolveElement(opts) : null;
    const container = rawTarget ? findScrollableContainer(rawTarget) : null;

    if (opts.virtualScroll) {
      const maxSteps = Math.max(1, Math.min(20, Number(opts.steps) || 6));
      const settleMs = Math.max(80, Math.min(1200, Number(opts.settleMs) || 260));
      const readHeight = () => container ? container.scrollHeight : (document.documentElement.scrollHeight || 0);
      const readTop = () => container ? container.scrollTop : (window.scrollY || 0);
      const readClient = () => container ? container.clientHeight : (window.innerHeight || 800);
      const startHeight = Math.round(readHeight());
      let prevHeight = startHeight;
      let stableStreak = 0;
      let stepsRun = 0;
      for (let step = 0; step < maxSteps; step += 1) {
        const delta = Number(opts.amount) || Math.max(240, Math.round(readClient() * 0.85));
        if (container) container.scrollTop += delta;
        else window.scrollBy(0, delta);
        stepsRun += 1;
        await settle(settleMs);
        const curH = Math.round(readHeight());
        const atEnd = readTop() + readClient() >= curH - 4;
        if (curH <= prevHeight + 4 && atEnd) {
          stableStreak += 1;
          if (stableStreak >= 2) break;
        } else {
          stableStreak = 0;
        }
        prevHeight = curH;
      }
      const endHeight = Math.round(readHeight());
      const diff = snapshotTree({ diff: true, maxChars: 3400 });
      return {
        ok: true,
        virtual_scroll: true,
        steps_executed: stepsRun,
        start_scroll_height: startHeight,
        end_scroll_height: endHeight,
        grew_px: Math.max(0, endHeight - startHeight),
        scroll_y: Math.round(readTop()),
        scroll_height: endHeight,
        at_bottom: readTop() + readClient() >= endHeight - 4,
        scrolled_target: container ? getStableRef(container) : 'window',
        ui_diff: diff.text,
      };
    }

    const amount = Number(opts.amount) || Math.round(((container && container.clientHeight) || window.innerHeight || 800) * 0.75);
    if (container) {
      if (dir === 'up') container.scrollTop -= amount;
      else if (dir === 'top') container.scrollTop = 0;
      else if (dir === 'bottom') container.scrollTop = container.scrollHeight;
      else container.scrollTop += amount;
    } else {
      if (dir === 'up') window.scrollBy(0, -amount);
      else if (dir === 'top') window.scrollTo(0, 0);
      else if (dir === 'bottom') window.scrollTo(0, document.documentElement.scrollHeight);
      else window.scrollBy(0, amount);
    }
    await settle(160);
    const diff = snapshotTree({ diff: true, viewportOnly: true, maxChars: 3000 });
    const sTop = container ? container.scrollTop : (window.scrollY || 0);
    const sHeight = container ? container.scrollHeight : (document.documentElement.scrollHeight || 0);
    const cHeight = container ? container.clientHeight : (window.innerHeight || 800);
    return {
      ok: true,
      scroll_y: Math.round(sTop),
      scroll_height: Math.round(sHeight),
      client_height: Math.round(cHeight),
      at_bottom: sTop + cHeight >= sHeight - 4,
      scrolled_target: container ? getStableRef(container) : 'window',
      ui_diff: diff.text,
    };
  }

  async function waitForAction(opts = {}) {
    const timeoutMs = Math.max(500, Math.min(30000, opts.timeoutMs || 10000));
    const gone = Boolean(opts.gone);
    const wantText = (opts.text || '').trim().toLowerCase();
    const wantSel = opts.selector || '';
    const wantUrl = (opts.urlContains || '').trim().toLowerCase();
    const wantIdle = Boolean(opts.networkIdle);
    const start = Date.now();

    const matches = () => {
      if (wantIdle) return inflight === 0 && document.readyState === 'complete';
      if (wantUrl) {
        const hit = location.href.toLowerCase().includes(wantUrl);
        return gone ? !hit : hit;
      }
      if (wantSel) {
        const el = document.querySelector(wantSel);
        const hit = Boolean(el && isVisible(el, false));
        return gone ? !hit : hit;
      }
      if (wantText) {
        const txt = ((document.body && document.body.innerText) || '').toLowerCase();
        const hit = txt.includes(wantText);
        return gone ? !hit : hit;
      }
      return document.readyState === 'complete';
    };

    if (matches()) {
      return { ok: true, waited_ms: 0, url: location.href, title: document.title || '' };
    }
    return new Promise((resolve) => {
      let finished = false;
      let timer = null;
      let iv = null;
      let obs = null;
      const done = (ok) => {
        if (finished) return;
        finished = true;
        if (timer) clearTimeout(timer);
        if (iv) clearInterval(iv);
        if (obs) obs.disconnect();
        resolve({ ok, waited_ms: Date.now() - start, url: location.href, title: document.title || '' });
      };
      const check = () => { if (matches()) done(true); };
      try {
        obs = new MutationObserver(check);
        obs.observe(document.documentElement || document.body, { childList: true, subtree: true, characterData: true, attributes: true });
      } catch (_) {}
      iv = setInterval(check, 150);
      timer = setTimeout(() => done(false), timeoutMs);
    });
  }

  function isNoiseNode(el) {
    const tag = el.tagName.toUpperCase();
    if (SKIP_TAGS.has(tag) || tag === 'NAV' || tag === 'FOOTER' || tag === 'ASIDE' || tag === 'DIALOG') return true;
    const cls = ((el.className && typeof el.className === 'string' ? el.className : '') + ' ' + (el.id || '')).toLowerCase();
    return NOISE_TOKENS.some((tok) => cls.includes(tok));
  }

  function extractMarkdown(opts = {}) {
    const maxChars = Math.max(800, Math.min(24000, opts.maxChars || 9000));
    const singleArticle = (() => {
      const arts = document.querySelectorAll('article');
      return arts.length === 1 ? arts[0] : null;
    })();
    const root = (opts.selector ? document.querySelector(opts.selector) : null)
      || document.querySelector('main')
      || singleArticle
      || document.body
      || document.documentElement;
    if (!root) return { url: location.href, title: document.title || '', markdown: '' };

    const chunks = [];
    function pushInline(text) {
      const t = collapseSpaces(text);
      if (!t.trim()) return;
      if (chunks.length > 0) {
        const prev = chunks[chunks.length - 1];
        const prevEnd = prev.length > 0 ? prev[prev.length - 1] : '\n';
        const nextStart = t[0];
        if (prevEnd !== ' ' && prevEnd !== '\n' && nextStart !== ' ' && nextStart !== '\n') {
          chunks.push(' ');
        }
      }
      chunks.push(t);
    }
    function emit(node) {
      if (!node) return;
      if (node.nodeType === 3) {
        pushInline(node.nodeValue || '');
        return;
      }
      if (node.nodeType !== 1) return;
      if (node.id && node.id.startsWith('__zbrowser_')) return;
      if (isNoiseNode(node)) return;
      const style = window.getComputedStyle(node);
      if (style && (style.display === 'none' || style.visibility === 'hidden')) return;

      const tag = node.tagName.toUpperCase();
      if (tag === 'PRE') {
        chunks.push('\n```\n' + (node.innerText || node.textContent || '') + '\n```\n');
        return;
      }
      if (isHeadingTag(tag)) {
        const lvl = parseInt(tag[1], 10);
        chunks.push('\n\n' + '#'.repeat(lvl) + ' ' + cleanText(node.innerText || '', 200) + '\n\n');
        return;
      }
      if (tag === 'A' && node.href && !node.href.startsWith('javascript:')) {
        const lbl = cleanText(node.innerText || '', 120);
        if (lbl) pushInline('[' + lbl + '](' + node.href + ')');
        return;
      }
      if (tag === 'BR' || tag === 'HR') {
        chunks.push('\n');
        return;
      }
      if (tag === 'LI') chunks.push('\n- ');
      if (
        tag === 'P' || tag === 'DIV' || tag === 'SECTION' || tag === 'TR'
        || tag === 'BLOCKQUOTE' || tag === 'DT' || tag === 'DD' || tag === 'FIGCAPTION'
      ) {
        chunks.push('\n');
      }
      if (tag === 'TD' || tag === 'TH') chunks.push(' | ');
      for (const child of node.childNodes) emit(child);
      if (node.shadowRoot) {
        for (const child of node.shadowRoot.childNodes) emit(child);
      }
      if (tag === 'P' || tag === 'DIV' || tag === 'BLOCKQUOTE') chunks.push('\n');
    }
    emit(root);
    let md = collapseBlankLines(chunks.join(''));
    if (md.length > maxChars) {
      md = md.slice(0, maxChars - 24) + '\n…[truncated at max_chars]';
    }
    return { url: location.href, title: document.title || '', markdown: md };
  }

  function setMarks(enable, opts = {}) {
    const id = '__zbrowser_marks';
    const existing = document.getElementById(id);
    if (existing) existing.remove();
    if (!enable) return { ok: true, count: 0 };
    const fullPage = Boolean(opts && opts.fullPage);
    if (!lastNodes.length || fullPage) {
      snapshotTree({ viewportOnly: !fullPage, maxChars: 2400 });
    }

    const layer = document.createElement('div');
    layer.id = id;
    const docW = Math.max(document.documentElement.scrollWidth || 0, window.innerWidth || 1280);
    const docH = Math.max(document.documentElement.scrollHeight || 0, window.innerHeight || 840);
    layer.style.cssText = fullPage
      ? ('position:absolute;left:0;top:0;width:' + docW + 'px;height:' + docH + 'px;pointer-events:none;z-index:2147483645;')
      : 'position:fixed;inset:0;pointer-events:none;z-index:2147483645;';

    let count = 0;
    const vw = window.innerWidth || 1280;
    const vh = window.innerHeight || 840;
    const sx = window.scrollX || 0;
    const sy = window.scrollY || 0;
    const placed = [];

    // Prefer interactive elements first so headings don't obscure inner links/buttons.
    const order = [];
    for (let i = 0; i < lastNodes.length; i += 1) {
      if (lastNodeMeta[i] && lastNodeMeta[i].interactive) order.push(i);
    }
    for (let i = 0; i < lastNodes.length; i += 1) {
      if (!lastNodeMeta[i] || !lastNodeMeta[i].interactive) order.push(i);
    }

    for (let k = 0; k < order.length && count < 120; k += 1) {
      const i = order[k];
      const el = lastNodes[i];
      if (!el || !el.isConnected) continue;
      const r = el.getBoundingClientRect();
      if (r.width < 4 || r.height < 4) continue;
      if (!fullPage && (r.bottom < 0 || r.top > vh || r.right < 0 || r.left > vw)) continue;
      const bx = Math.max(0, Math.round(fullPage ? r.left + sx : r.left));
      const by = Math.max(0, Math.round(fullPage ? r.top + sy : r.top));
      const overlaps = placed.some((p) => Math.abs(p[0] - bx) < 16 && Math.abs(p[1] - by) < 14);
      if (overlaps) continue;
      placed.push([bx, by]);
      const badge = document.createElement('span');
      badge.textContent = String(i);
      badge.style.cssText = (fullPage ? 'position:absolute;' : 'position:fixed;')
        + 'left:' + bx + 'px;top:' + by + 'px;background:#ea5829;color:#0a0a0b;'
        + 'font:700 10px/1 ui-monospace,monospace;padding:2px 4px;border-radius:3px;'
        + 'box-shadow:0 1px 4px rgba(0,0,0,0.6);';
      layer.appendChild(badge);
      count += 1;
    }
    document.documentElement.appendChild(layer);
    return { ok: true, count };
  }

  function getNetwork(opts = {}) {
    const limit = Math.max(1, Math.min(MAX_RING, opts.limit || 25));
    const filter = (opts.filter || '').trim().toLowerCase();
    let list = netRing.slice();
    if (filter) list = list.filter((e) => (e.url || '').toLowerCase().includes(filter));
    const out = list.slice(-limit);
    if (opts.clear) netRing.length = 0;
    return { inflight, total: netRing.length, entries: out };
  }

  function getConsole(opts = {}) {
    const limit = Math.max(1, Math.min(MAX_RING, opts.limit || 25));
    const level = (opts.level || '').trim().toLowerCase();
    let list = consoleRing.slice();
    if (level) list = list.filter((e) => e.level === level);
    const out = list.slice(-limit);
    if (opts.clear) consoleRing.length = 0;
    return { total: consoleRing.length, entries: out };
  }

  function extractStructured() {
    const og = {};
    const twitter = {};
    let description = '';
    let author = '';
    let publishedAt = '';
    for (const m of document.querySelectorAll('meta')) {
      const content = cleanText(m.getAttribute('content') || '', 260);
      if (!content) continue;
      const prop = (m.getAttribute('property') || '').trim().toLowerCase();
      const name = (m.getAttribute('name') || '').trim().toLowerCase();
      if (prop.startsWith('og:')) og[prop.slice(3)] = content;
      if (prop === 'article:published_time' && !publishedAt) publishedAt = content;
      if (prop === 'article:author' && !author) author = content;
      if (name.startsWith('twitter:')) twitter[name.slice(8)] = content;
      if (name === 'description' && !description) description = content;
      if (name === 'author' && !author) author = content;
    }
    const canonicalEl = document.querySelector('link[rel="canonical"]');
    const canonical = canonicalEl ? (canonicalEl.href || canonicalEl.getAttribute('href') || '') : '';
    const feeds = [];
    for (const l of document.querySelectorAll('link[rel="alternate"]')) {
      const ty = (l.getAttribute('type') || '').toLowerCase();
      if ((ty.includes('rss') || ty.includes('atom') || ty.includes('feed')) && l.href && feeds.length < 8) {
        feeds.push(l.href);
      }
    }
    const jsonLd = [];
    for (const s of document.querySelectorAll('script[type*="ld+json"]')) {
      if (jsonLd.length >= 12) break;
      try {
        const parsed = JSON.parse(s.textContent || '');
        if (Array.isArray(parsed)) {
          for (const item of parsed) {
            if (jsonLd.length < 12) jsonLd.push(item);
          }
        } else if (parsed && Array.isArray(parsed['@graph'])) {
          for (const item of parsed['@graph']) {
            if (jsonLd.length < 12) jsonLd.push(item);
          }
        } else if (parsed && typeof parsed === 'object') {
          jsonLd.push(parsed);
        }
      } catch (_) {}
    }
    const tables = [];
    for (const tbl of document.querySelectorAll('table')) {
      if (tables.length >= 6) break;
      const capEl = tbl.querySelector('caption');
      const caption = capEl ? cleanText(capEl.innerText || '', 120) : '';
      const headers = [];
      const rows = [];
      for (const tr of tbl.querySelectorAll('tr')) {
        if (rows.length >= 24) break;
        const ths = Array.from(tr.querySelectorAll('th')).map((c) => cleanText(c.innerText || '', 100));
        const tds = Array.from(tr.querySelectorAll('td')).map((c) => cleanText(c.innerText || '', 100));
        if (ths.length > 0 && tds.length === 0 && headers.length === 0) {
          headers.push(...ths);
        } else if (tds.length > 0 || ths.length > 0) {
          rows.push(tds.length > 0 ? tds : ths);
        }
      }
      if (headers.length > 0 || rows.length > 0) {
        tables.push({ caption, headers, rows });
      }
    }
    return {
      url: location.href,
      title: document.title || '',
      description,
      canonical,
      author,
      published_at: publishedAt,
      open_graph: og,
      twitter_card: twitter,
      feeds,
      json_ld: jsonLd,
      tables,
    };
  }

  function inspectAction(opts = {}) {
    const el = resolveElement(opts);
    if (!el) return { ok: false, error: 'Element not found for inspect target' };
    if (opts.scrollIntoView) {
      ensureInViewport(el);
    }
    const r = el.getBoundingClientRect();
    const cx = Math.round((r.left + r.width / 2) * 10) / 10;
    const cy = Math.round((r.top + r.height / 2) * 10) / 10;
    const vw = window.innerWidth || 1280;
    const vh = window.innerHeight || 840;
    const inViewport = r.bottom >= 0 && r.top <= vh && r.right >= 0 && r.left <= vw;
    const st = window.getComputedStyle(el);
    let occluded = false;
    let occludedBy = '';
    if (inViewport && r.width >= 1 && r.height >= 1) {
      const topEl = document.elementFromPoint(cx, cy);
      if (topEl && topEl !== el && !el.contains(topEl) && !topEl.contains(el)) {
        occluded = true;
        const tid = topEl.id ? '#' + topEl.id : '';
        const tcls = typeof topEl.className === 'string' && topEl.className.trim()
          ? '.' + collapseSpaces(topEl.className).trim().split(' ').slice(0, 2).join('.')
          : '';
        occludedBy = topEl.tagName.toLowerCase() + tid + tcls;
        const tlbl = cleanText(elementLabel(topEl), 50);
        if (tlbl) occludedBy += ' "' + tlbl + '"';
      }
    }
    return {
      ok: true,
      ref: getStableRef(el),
      tag: el.tagName.toLowerCase(),
      role: elementRole(el),
      label: cleanText(elementLabel(el), 110),
      rect: {
        x: Math.round(r.left * 10) / 10,
        y: Math.round(r.top * 10) / 10,
        width: Math.round(r.width * 10) / 10,
        height: Math.round(r.height * 10) / 10,
        center_x: cx,
        center_y: cy,
        in_viewport: inViewport,
      },
      styles: st ? {
        display: st.display,
        visibility: st.visibility,
        opacity: st.opacity,
        pointer_events: st.pointerEvents,
        position: st.position,
        z_index: st.zIndex,
        overflow: st.overflow,
        color: st.color,
        background_color: st.backgroundColor,
        font_size: st.fontSize,
      } : {},
      disabled: Boolean(el.disabled || el.getAttribute('aria-disabled') === 'true'),
      occluded,
      occluded_by: occludedBy,
      url: location.href,
    };
  }

  function parseCssRgba(raw) {
    if (!raw || typeof raw !== 'string') return null;
    const s = raw.trim().toLowerCase();
    if (s === 'transparent') return [0, 0, 0, 0];
    const open = s.indexOf('(');
    const close = s.lastIndexOf(')');
    if (open < 0 || close <= open || (!s.startsWith('rgb(') && !s.startsWith('rgba('))) return null;
    const inner = s.slice(open + 1, close);
    const parts = [];
    let token = '';
    for (let i = 0; i < inner.length; i += 1) {
      const ch = inner[i];
      if (ch === ',' || ch === '/' || ch === ' ' || ch === '\t') {
        if (token) {
          parts.push(Number(token));
          token = '';
        }
      } else {
        token += ch;
      }
    }
    if (token) parts.push(Number(token));
    if (parts.length < 3 || parts.slice(0, 3).some((n) => !Number.isFinite(n))) return null;
    const a = parts.length >= 4 && Number.isFinite(parts[3]) ? parts[3] : 1;
    return [parts[0], parts[1], parts[2], a];
  }

  function relLuminance(r, g, b) {
    const chan = [r, g, b].map((c) => {
      const v = Math.max(0, Math.min(255, c)) / 255;
      return v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4);
    });
    return 0.2126 * chan[0] + 0.7152 * chan[1] + 0.0722 * chan[2];
  }

  function contrastRatio(fg, bg) {
    const l1 = relLuminance(fg[0], fg[1], fg[2]);
    const l2 = relLuminance(bg[0], bg[1], bg[2]);
    const hi = Math.max(l1, l2);
    const lo = Math.min(l1, l2);
    return Math.round(((hi + 0.05) / (lo + 0.05)) * 100) / 100;
  }

  function effectiveBgColor(el) {
    let cur = el;
    while (cur && cur.nodeType === 1) {
      const st = window.getComputedStyle(cur);
      const parsed = parseCssRgba(st && st.backgroundColor);
      if (parsed && parsed[3] >= 0.85) return parsed;
      cur = cur.parentElement;
    }
    return [255, 255, 255, 1];
  }

  function shortSelector(el) {
    const tag = (el.tagName || '').toLowerCase();
    const id = el.id ? '#' + el.id : '';
    const cls = typeof el.className === 'string' && el.className.trim()
      ? '.' + collapseSpaces(el.className).trim().split(' ').slice(0, 2).join('.')
      : '';
    return tag + id + cls;
  }

  function auditLayoutAction(opts = {}) {
    const maxFindings = Math.max(5, Math.min(80, Number(opts.maxFindings) || 40));
    const normalMin = Number(opts.minContrastNormal) || 4.5;
    const largeMin = Number(opts.minContrastLarge) || 3.0;
    const vw = window.innerWidth || 1280;
    const vh = window.innerHeight || 840;
    const docScrollW = document.documentElement ? (document.documentElement.scrollWidth || vw) : vw;
    const findings = [];
    const counts = {
      horizontal_overflow: 0,
      clipped_text: 0,
      broken_image: 0,
      overlapping_controls: 0,
      low_contrast: 0,
      small_target: 0,
      missing_label: 0,
    };
    const pushFinding = (kind, severity, el, detail) => {
      counts[kind] = (counts[kind] || 0) + 1;
      if (findings.length < maxFindings) {
        findings.push({
          kind,
          severity,
          ref: el ? getStableRef(el) : '',
          element: el ? shortSelector(el) : 'document',
          detail,
        });
      }
    };

    if (docScrollW > vw + 2) {
      pushFinding('horizontal_overflow', 'high', null, 'document.scrollWidth (' + docScrollW + 'px) exceeds viewport (' + vw + 'px)');
    }

    const interactiveRects = [];
    const all = Array.from(document.querySelectorAll('*')).slice(0, 1200);
    for (const el of all) {
      if (!el || (el.id && el.id.startsWith('__zbrowser_'))) continue;
      const tag = (el.tagName || '').toUpperCase();
      if (SKIP_TAGS.has(tag)) continue;
      const r = el.getBoundingClientRect();
      if (r.width < 1 || r.height < 1) continue;
      const st = window.getComputedStyle(el);
      if (!st || st.display === 'none' || st.visibility === 'hidden' || Number(st.opacity) === 0) continue;

      if (r.right > vw + 4 && r.left < vw) {
        pushFinding('horizontal_overflow', 'medium', el, 'extends ' + Math.round(r.right - vw) + 'px past right viewport edge');
      }

      if ((st.overflowX === 'hidden' || st.overflow === 'hidden') && el.scrollWidth > el.clientWidth + 4 && el.clientWidth > 12) {
        const txt = cleanText(el.innerText || '', 60);
        if (txt) {
          pushFinding('clipped_text', 'medium', el, 'scrollWidth=' + el.scrollWidth + ' > clientWidth=' + el.clientWidth + ' ("' + txt + '")');
        }
      }

      if (tag === 'IMG') {
        if (el.complete && el.naturalWidth === 0) {
          pushFinding('broken_image', 'high', el, 'broken image src="' + cleanText(el.getAttribute('src') || '', 90) + '"');
        }
        if (!(el.getAttribute('alt') || '').trim() && r.width >= 32 && r.height >= 32) {
          pushFinding('missing_label', 'low', el, 'image missing alt attribute (' + Math.round(r.width) + 'x' + Math.round(r.height) + ')');
        }
      }

      const role = elementRole(el);
      const isInteractive = INTERACTIVE_TAGS.has(tag) || INTERACTIVE_ROLES.has(role);
      if (isInteractive) {
        if (r.width < 24 || r.height < 24) {
          pushFinding('small_target', 'low', el, 'interactive target ' + Math.round(r.width) + 'x' + Math.round(r.height) + 'px (< 24x24px)');
        }
        const lbl = cleanText(elementLabel(el), 60);
        if (!lbl && tag !== 'INPUT') {
          pushFinding('missing_label', 'medium', el, 'interactive ' + tag.toLowerCase() + ' has no accessible label');
        }
        if (interactiveRects.length < 180) {
          interactiveRects.push({ el, r });
        }
      }

      // Direct text-node contrast check (WCAG 2.1 AA)
      let hasDirectText = false;
      for (const ch of el.childNodes) {
        if (ch.nodeType === 3 && (ch.nodeValue || '').trim().length >= 2) {
          hasDirectText = true;
          break;
        }
      }
      if (hasDirectText) {
        const fg = parseCssRgba(st.color);
        const bg = effectiveBgColor(el);
        if (fg && bg) {
          const ratio = contrastRatio(fg, bg);
          const fontPx = parseFloat(st.fontSize) || 16;
          const fontW = parseInt(st.fontWeight, 10) || 400;
          const isLarge = fontPx >= 24 || (fontPx >= 18.66 && fontW >= 700);
          const threshold = isLarge ? largeMin : normalMin;
          if (ratio < threshold) {
            const sample = cleanText(el.innerText || '', 45);
            pushFinding(
              'low_contrast',
              'medium',
              el,
              'contrast ' + ratio + ':1 < ' + threshold + ':1 (fg=' + st.color + ', bg=rgb(' + bg[0] + ',' + bg[1] + ',' + bg[2] + ')) "' + sample + '"'
            );
          }
        }
      }
    }

    for (let i = 0; i < interactiveRects.length; i += 1) {
      const a = interactiveRects[i];
      for (let j = i + 1; j < interactiveRects.length; j += 1) {
        const b = interactiveRects[j];
        if (a.el.contains(b.el) || b.el.contains(a.el)) continue;
        const ox = Math.min(a.r.right, b.r.right) - Math.max(a.r.left, b.r.left);
        const oy = Math.min(a.r.bottom, b.r.bottom) - Math.max(a.r.top, b.r.top);
        if (ox >= 6 && oy >= 6) {
          pushFinding(
            'overlapping_controls',
            'high',
            a.el,
            'overlaps ' + shortSelector(b.el) + ' by ' + Math.round(ox) + 'x' + Math.round(oy) + 'px'
          );
        }
      }
    }

    const totalIssues = Object.values(counts).reduce((acc, n) => acc + n, 0);
    return {
      ok: true,
      audit: true,
      url: location.href,
      viewport: { width: vw, height: vh, document_scroll_width: docScrollW },
      total_issues: totalIssues,
      counts,
      findings,
    };
  }

  function pageHtmlAction(opts = {}) {
    const maxBytes = Math.max(4096, Math.min(1024 * 1024, Number(opts.maxBytes) || 512 * 1024));
    let html = (document.documentElement && document.documentElement.outerHTML) || '';
    if (html.length > maxBytes) html = html.slice(0, maxBytes);
    return { url: location.href, title: document.title || '', html };
  }

  window.__zbrowser = {
    __v: 5,
    tree: snapshotTree,
    extract: extractMarkdown,
    extractStructured,
    pageHtml: pageHtmlAction,
    inspect: inspectAction,
    auditLayout: auditLayoutAction,
    click: clickAction,
    hover: hoverAction,
    tagUploadTarget,
    type: typeAction,
    fillForm: fillFormAction,
    select: selectAction,
    scroll: scrollAction,
    waitFor: waitForAction,
    mark: setMarks,
    network: getNetwork,
    console: getConsole,
    showBanner,
    hideBanner,
    info: () => ({ url: location.href, title: document.title || '', readyState: document.readyState, inflight }),
  };
})();
