(() => {
  if (window.__zbrowser && window.__zbrowser.__v === 11) return;

  // ─── Stealth Fingerprint Hygiene (runs at DOCUMENT_START; zero regex) ───
  (() => {
    try {
      const navProto = typeof Navigator !== 'undefined' && Navigator.prototype ? Navigator.prototype : navigator;
      Object.defineProperty(navProto, 'webdriver', { get: () => false, configurable: true });
      if (!navigator.languages || navigator.languages.length === 0) {
        Object.defineProperty(navProto, 'languages', { get: () => ['en-US', 'en'], configurable: true });
      }
      if (!navigator.hardwareConcurrency || navigator.hardwareConcurrency <= 1) {
        Object.defineProperty(navProto, 'hardwareConcurrency', { get: () => 8, configurable: true });
      }
      if (!('deviceMemory' in navigator)) {
        Object.defineProperty(navProto, 'deviceMemory', { get: () => 8, configurable: true });
      }
      if (!navigator.plugins || navigator.plugins.length === 0) {
        const fakePlugins = [
          { name: 'PDF Viewer', filename: 'internal-pdf-viewer', description: 'Portable Document Format' },
          { name: 'Chrome PDF Viewer', filename: 'internal-pdf-viewer', description: 'Portable Document Format' },
          { name: 'WebKit built-in PDF', filename: 'internal-pdf-viewer', description: 'Portable Document Format' },
        ];
        Object.defineProperty(navProto, 'plugins', { get: () => fakePlugins, configurable: true });
      }
      if (typeof window.chrome === 'undefined') {
        window.chrome = { runtime: {}, app: { isInstalled: false } };
      }
      if (window.outerWidth === 0) {
        Object.defineProperty(window, 'outerWidth', { get: () => window.innerWidth || 1280, configurable: true });
      }
      if (window.outerHeight === 0) {
        Object.defineProperty(window, 'outerHeight', { get: () => (window.innerHeight || 840) + 64, configurable: true });
      }
      if (typeof Permissions !== 'undefined' && Permissions.prototype && typeof Permissions.prototype.query === 'function') {
        const origPermQuery = Permissions.prototype.query;
        Permissions.prototype.query = function (desc) {
          if (desc && desc.name === 'notifications') {
            const st = typeof Notification !== 'undefined' && Notification.permission ? Notification.permission : 'default';
            return Promise.resolve({ state: st === 'default' ? 'prompt' : st, onchange: null });
          }
          return origPermQuery.apply(this, arguments);
        };
      }
      const patchWebGl = (ctor) => {
        if (!ctor || !ctor.prototype || !ctor.prototype.getParameter) return;
        const orig = ctor.prototype.getParameter;
        ctor.prototype.getParameter = function (param) {
          if (param === 37445) return 'Intel Inc.';
          if (param === 37446) return 'Intel Iris OpenGL Engine';
          return orig.apply(this, arguments);
        };
      };
      if (typeof WebGLRenderingContext !== 'undefined') patchWebGl(WebGLRenderingContext);
      if (typeof WebGL2RenderingContext !== 'undefined') patchWebGl(WebGL2RenderingContext);
    } catch (_) {}
  })();

  // ─── Smart Media & Memory Diet (steers players to lightweight H.264 <= 720p30; zero regex) ───
  const mediaDietState = { enabled: true };
  function isHeavySoftwareCodecQuery(mimeStr) {
    if (!mediaDietState.enabled || !mimeStr) return false;
    const s = String(mimeStr).toLowerCase();
    const heavyTokens = ['vp09', 'vp9', 'av01', 'av1', 'hev1', 'hvc1', 'smpte2084', 'framerate=60'];
    for (let i = 0; i < heavyTokens.length; i += 1) {
      if (s.includes(heavyTokens[i])) return true;
    }
    const wIdx = s.indexOf('width=');
    if (wIdx !== -1) {
      const wVal = parseInt(s.slice(wIdx + 6), 10);
      if (!Number.isNaN(wVal) && wVal > 1280) return true;
    }
    const hIdx = s.indexOf('height=');
    if (hIdx !== -1) {
      const hVal = parseInt(s.slice(hIdx + 7), 10);
      if (!Number.isNaN(hVal) && hVal > 720) return true;
    }
    return false;
  }
  (() => {
    try {
      if (typeof MediaSource !== 'undefined' && typeof MediaSource.isTypeSupported === 'function') {
        const origMse = MediaSource.isTypeSupported.bind(MediaSource);
        MediaSource.isTypeSupported = (type) => (isHeavySoftwareCodecQuery(type) ? false : origMse(type));
      }
      if (typeof HTMLMediaElement !== 'undefined' && HTMLMediaElement.prototype && typeof HTMLMediaElement.prototype.canPlayType === 'function') {
        const origCan = HTMLMediaElement.prototype.canPlayType;
        HTMLMediaElement.prototype.canPlayType = function (type) {
          return isHeavySoftwareCodecQuery(type) ? '' : origCan.call(this, type);
        };
      }
    } catch (_) {}
  })();

  function trimMediaAndCaches() {
    let suppressed = 0;
    try {
      const nodes = document.querySelectorAll('#cinematics canvas, ytd-watch-flexy #cinematics');
      for (let i = 0; i < nodes.length; i += 1) {
        if (nodes[i] && nodes[i].style) {
          nodes[i].style.display = 'none';
          suppressed += 1;
        }
      }
    } catch (_) {}
    return { suppressed_ambient_nodes: suppressed };
  }
  try {
    window.addEventListener('DOMContentLoaded', () => { setTimeout(trimMediaAndCaches, 800); }, { once: true });
  } catch (_) {}

  // ─── Non-Blocking Configurable JS Dialog Traps ───
  const dialogRing = [];
  const dialogPolicy = { accept: true, promptText: null };
  (() => {
    try {
      window.alert = (msg) => {
        const text = String(msg === undefined ? '' : msg);
        dialogRing.push({ type: 'alert', message: text, handled: true, ts: Date.now() });
        if (dialogRing.length > 32) dialogRing.shift();
      };
      window.confirm = (msg) => {
        const text = String(msg === undefined ? '' : msg);
        dialogRing.push({ type: 'confirm', message: text, accepted: Boolean(dialogPolicy.accept), ts: Date.now() });
        if (dialogRing.length > 32) dialogRing.shift();
        return Boolean(dialogPolicy.accept);
      };
      window.prompt = (msg, defaultVal) => {
        const text = String(msg === undefined ? '' : msg);
        const out = dialogPolicy.accept
          ? (dialogPolicy.promptText !== null ? dialogPolicy.promptText : String(defaultVal || ''))
          : null;
        dialogRing.push({ type: 'prompt', message: text, response: out, ts: Date.now() });
        if (dialogRing.length > 32) dialogRing.shift();
        return out;
      };
      window.print = () => {};
    } catch (_) {}
  })();

  function configureDialog(accept, promptText) {
    dialogPolicy.accept = accept !== false;
    dialogPolicy.promptText = typeof promptText === 'string' ? promptText : null;
    return { ok: true, accept: dialogPolicy.accept, dialogs_seen: dialogRing.length };
  }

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
  const refSignatureMap = new Map();
  const axIdToNode = new Map();
  let lastResolveHealed = false;
  let nextRefSeq = 1;
  let nextAxSeq = 1;
  let inflight = 0;
  let lastNodes = [];
  let lastNodeMeta = [];
  let prevSnapshotMap = new Map();
  let activeFrameDoc = null;
  let activeFrameId = 'main';
  let activeRoutes = [];
  let overlayState = {
    beam_enabled: true,
    beam_style: 'md',
    beam_color_variant: 'theme_accent',
    beam_strength: 0.75,
    cursor_enabled: true,
    cursor_style: 'bibata_modern_classic',
    cursor_size_px: 26,
    floating_menu_enabled: true,
    floating_menu_position: 'bottom-center',
    page_agent_hud: true,
    theme: {
      bg: '#0a0a0b',
      surface: '#141417',
      border: '#26262b',
      text: '#f5f5f6',
      muted: '#a1a1aa',
      accent: '#ea5829',
      mode: 'dark',
    },
    paused: false,
    marksOn: false,
    menuHidden: false,
    active: false,
    cursorX: 64,
    cursorY: 64,
    cursorMode: 'default',
    lastStatus: 'Zenko Ready',
  };

  function currentDoc() {
    try {
      if (activeFrameDoc && activeFrameDoc.documentElement) return activeFrameDoc;
    } catch (_) {
      activeFrameDoc = null;
      activeFrameId = 'main';
    }
    return document;
  }

  function matchRoutePattern(pattern, url) {
    const p = String(pattern || '').toLowerCase();
    const u = String(url || '').toLowerCase();
    if (!p) return false;
    if (!p.includes('*')) return u.includes(p);
    const parts = p.split('*');
    let idx = 0;
    for (let i = 0; i < parts.length; i += 1) {
      const seg = parts[i];
      if (!seg) continue;
      const found = u.indexOf(seg, idx);
      if (found < 0) return false;
      idx = found + seg.length;
    }
    return true;
  }

  function findMatchingRoute(url) {
    for (let i = 0; i < activeRoutes.length; i += 1) {
      const r = activeRoutes[i];
      if (r && matchRoutePattern(r.pattern, url)) return r;
    }
    return null;
  }

  function tokenizeSimple(str) {
    const out = new Set();
    const s = String(str || '').toLowerCase();
    let cur = '';
    for (let i = 0; i < s.length; i += 1) {
      const code = s.charCodeAt(i);
      const isAlphaNum =
        (code >= 48 && code <= 57) ||
        (code >= 97 && code <= 122) ||
        code === 95;
      if (isAlphaNum) {
        cur += s[i];
      } else if (cur.length > 0) {
        out.add(cur);
        cur = '';
      }
    }
    if (cur.length > 0) out.add(cur);
    return out;
  }

  function tokenJaccard(a, b) {
    const ta = tokenizeSimple(a);
    const tb = tokenizeSimple(b);
    if (ta.size === 0 || tb.size === 0) return 0;
    let inter = 0;
    for (const tok of ta) {
      if (tb.has(tok)) inter += 1;
    }
    const union = ta.size + tb.size - inter;
    return union > 0 ? inter / union : 0;
  }

  function captureRefSignature(el) {
    if (!el || el.nodeType !== 1) return null;
    return {
      tag: (el.tagName || '').toUpperCase(),
      id: (el.id || '').trim(),
      role: elementRole(el),
      label: elementLabel(el).toLowerCase(),
      nameAttr: (el.getAttribute('name') || '').trim().toLowerCase(),
      href: (el.getAttribute('href') || '').trim(),
      placeholder: (el.getAttribute('placeholder') || '').trim().toLowerCase(),
      inputType: (el.getAttribute('type') || '').trim().toLowerCase(),
      testId: (el.getAttribute('data-testid') || el.getAttribute('data-test-id') || '').trim(),
    };
  }

  function getStableRef(el) {
    if (!el) return '';
    const existing = nodeToRef.get(el);
    if (existing) {
      refToNode.set(existing, el);
      const sig = captureRefSignature(el);
      if (sig) refSignatureMap.set(existing, sig);
      return existing;
    }
    const id = 'e' + String(nextRefSeq++);
    nodeToRef.set(el, id);
    refToNode.set(id, el);
    const sig = captureRefSignature(el);
    if (sig) refSignatureMap.set(id, sig);
    if (refToNode.size > 1200) {
      for (const [k, node] of refToNode.entries()) {
        if (!node || !node.isConnected) refToNode.delete(k);
        if (refToNode.size <= 800) break;
      }
    }
    if (refSignatureMap.size > 1400) {
      for (const k of refSignatureMap.keys()) {
        if (!refToNode.has(k)) refSignatureMap.delete(k);
        if (refSignatureMap.size <= 900) break;
      }
    }
    return id;
  }

  function healStaleRef(key) {
    const sig = refSignatureMap.get(key);
    if (!sig) return null;
    const doc = currentDoc();

    if (sig.id) {
      const byId = doc.getElementById ? doc.getElementById(sig.id) : null;
      if (byId && byId.isConnected && isVisible(byId, false) && (byId.tagName || '').toUpperCase() === sig.tag) {
        refToNode.set(key, byId);
        nodeToRef.set(byId, key);
        const freshSig = captureRefSignature(byId);
        if (freshSig) refSignatureMap.set(key, freshSig);
        lastResolveHealed = true;
        return byId;
      }
    }

    const candidates = [];
    walkDom(doc.body || doc.documentElement, candidates, false, 320);
    let bestEl = null;
    let bestScore = 0;
    let secondScore = 0;

    for (let i = 0; i < candidates.length; i += 1) {
      const cand = candidates[i];
      const el = cand.el;
      if (!el || !el.isConnected) continue;
      let score = 0;
      const tag = (el.tagName || '').toUpperCase();
      const id = (el.id || '').trim();
      const testId = (el.getAttribute('data-testid') || el.getAttribute('data-test-id') || '').trim();
      const label = (cand.label || '').toLowerCase();
      const nameAttr = (el.getAttribute('name') || '').trim().toLowerCase();
      const href = (el.getAttribute('href') || '').trim();
      const placeholder = (el.getAttribute('placeholder') || '').trim().toLowerCase();
      const inputType = (el.getAttribute('type') || '').trim().toLowerCase();

      if (sig.testId && testId === sig.testId) score += 110;
      if (sig.id && id === sig.id) score += 100;
      if (tag === sig.tag) score += 20;
      if (cand.role === sig.role) score += 25;
      if (sig.label) {
        if (label === sig.label) {
          score += 55;
        } else {
          const jac = tokenJaccard(sig.label, label);
          if (jac >= 0.6) score += 35;
          else if (sig.label.length >= 4 && (label.includes(sig.label) || sig.label.includes(label))) score += 20;
        }
      }
      if (sig.nameAttr && nameAttr === sig.nameAttr) score += 35;
      if (sig.href && href === sig.href) score += 35;
      if (sig.placeholder && placeholder === sig.placeholder) score += 30;
      if (sig.inputType && inputType === sig.inputType) score += 10;

      if (score > bestScore) {
        secondScore = bestScore;
        bestScore = score;
        bestEl = el;
      } else if (score > secondScore) {
        secondScore = score;
      }
    }

    if (bestEl && bestScore >= 65 && (bestScore >= 100 || bestScore - secondScore >= 10)) {
      refToNode.set(key, bestEl);
      nodeToRef.set(bestEl, key);
      const freshSig = captureRefSignature(bestEl);
      if (freshSig) refSignatureMap.set(key, freshSig);
      lastResolveHealed = true;
      return bestEl;
    }
    return null;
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
        const matchedRoute = findMatchingRoute(url);
        if (matchedRoute) {
          if (matchedRoute.action === 'block') {
            pushRing(netRing, {
              kind: 'fetch',
              method,
              url: cleanText(url, 220),
              status: 0,
              ok: false,
              ms: 0,
              ts: Date.now(),
              mime: '',
              size: 0,
              error: 'blocked by zbrowser route',
            });
            return Promise.reject(new TypeError('Blocked by zbrowser route: ' + matchedRoute.pattern));
          }
          if (matchedRoute.action === 'mock') {
            const st = Number(matchedRoute.status) || 200;
            const ct = matchedRoute.content_type || 'application/json';
            const body = String(matchedRoute.body || '');
            pushRing(netRing, {
              kind: 'fetch',
              method,
              url: cleanText(url, 220),
              status: st,
              ok: st >= 200 && st < 400,
              ms: 0,
              ts: Date.now(),
              ct: cleanText(ct, 60),
              mime: cleanText(ct.split(';')[0] || '', 60),
              size: body.length,
              preview: cleanText(body, 240),
            });
            return Promise.resolve(new Response(body, { status: st, headers: { 'content-type': ct } }));
          }
        }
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
    const doc = currentDoc();
    walkDom(doc.body || doc.documentElement, found, viewportOnly, 320);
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

    const mediaLine = quickMediaStatusLine(doc, found);
    const header = 'URL: ' + location.href + '\nTitle: ' + cleanText(document.title || '', 120)
      + (mediaLine ? '\n' + mediaLine : '')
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
    lastResolveHealed = false;
    if (!target) return null;
    if (target.ref) {
      let key = String(target.ref).trim();
      while (key.startsWith('@')) key = key.slice(1);
      const byRef = refToNode.get(key);
      if (byRef && byRef.isConnected) return byRef;
      const healed = healStaleRef(key);
      if (healed) return healed;
    }
    if (typeof target.index === 'number' && target.index >= 0 && target.index < lastNodes.length) {
      const el = lastNodes[target.index];
      if (el && el.isConnected) return el;
    }
    if (target.selector) {
      const el = currentDoc().querySelector(target.selector) || document.querySelector(target.selector);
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

  // ─── Shadow DOM Overlay: Authentic Libraries.dev Border Beam & Aura + Bibata Cursor + Floating Menu ───
  const BEAM_RGB_PALETTES = {
    colorful: [
      [255, 50, 100], [40, 140, 255], [50, 200, 80], [30, 185, 170], [100, 70, 255],
      [40, 140, 255], [255, 120, 40], [240, 50, 180], [180, 40, 240],
    ],
    mono: [
      [215, 215, 220], [165, 165, 172], [190, 190, 198], [150, 150, 158], [205, 205, 212],
      [175, 175, 182], [225, 225, 230], [170, 170, 178], [195, 195, 202],
    ],
    ocean: [
      [100, 80, 220], [60, 120, 255], [80, 100, 200], [50, 140, 220], [120, 80, 255],
      [70, 130, 255], [140, 100, 240], [90, 110, 230], [130, 70, 255],
    ],
    sunset: [
      [255, 80, 50], [255, 160, 40], [255, 120, 60], [255, 200, 50], [255, 100, 80],
      [255, 180, 60], [255, 60, 60], [255, 140, 50], [255, 90, 70],
    ],
    forest: [
      [46, 160, 90], [30, 190, 120], [70, 180, 70], [20, 150, 130], [90, 200, 80],
      [40, 170, 110], [120, 210, 70], [35, 145, 100], [60, 195, 140],
    ],
    candy: [
      [240, 70, 170], [255, 90, 140], [215, 60, 200], [255, 110, 180], [200, 80, 240],
      [250, 60, 150], [230, 120, 220], [245, 85, 165], [210, 70, 230],
    ],
    ice: [
      [90, 200, 240], [60, 175, 230], [130, 220, 250], [70, 190, 215], [110, 210, 255],
      [50, 165, 220], [150, 230, 250], [85, 195, 235], [65, 180, 245],
    ],
    gold: [
      [240, 190, 60], [255, 210, 90], [225, 165, 40], [250, 200, 70], [255, 225, 120],
      [230, 175, 50], [245, 205, 85], [215, 155, 35], [255, 215, 100],
    ],
  };

  // Authentic Libraries.dev 9 organic perimeter light-blob coordinates + region/quadrant oscillators.
  const AURA_BLOBS = [
    { x: '33%', y: '-4%', w: 260, h: 92, region: 1, quad: 'tl' },
    { x: '12%', y: '-3%', w: 220, h: 82, region: 2, quad: 'tl' },
    { x: '0%', y: '68%', w: 96, h: 240, region: 3, quad: 'bl' },
    { x: '0%', y: '30%', w: 78, h: 180, region: 1, quad: 'bl' },
    { x: '74%', y: '102%', w: 340, h: 94, region: 2, quad: 'br' },
    { x: '46%', y: '102%', w: 240, h: 78, region: 3, quad: 'br' },
    { x: '92%', y: '-2%', w: 250, h: 86, region: 1, quad: 'tr' },
    { x: '100%', y: '27%', w: 92, h: 210, region: 2, quad: 'tr' },
    { x: '100%', y: '72%', w: 110, h: 230, region: 3, quad: 'tr' },
  ];

  const BIBATA_PRESETS = {
    bibata_modern_classic: { shape: 'modern', body: '#000000', outline: '#ffffff', accent: '#000000' },
    bibata_modern_ice: { shape: 'modern', body: '#ffffff', outline: '#000000', accent: '#ffffff' },
    bibata_modern_amber: { shape: 'modern', body: '#ff8300', outline: '#ffffff', accent: '#001524' },
    bibata_zenko: { shape: 'modern', body: 'theme_accent', outline: '#ffffff', accent: '#0a0a0b' },
    bibata_original_classic: { shape: 'original', body: '#000000', outline: '#ffffff', accent: '#000000' },
    bibata_original_ice: { shape: 'original', body: '#ffffff', outline: '#000000', accent: '#ffffff' },
    bibata_original_amber: { shape: 'original', body: '#ff8300', outline: '#ffffff', accent: '#001524' },
  };

  let overlayHost = null;
  let overlayShadow = null;
  let overlayEls = null;
  let lastOverlayCssKey = '';
  let bannerTimer = null;
  let cursorBadgeTimer = null;
  let overlayHiddenForCapture = false;
  let beamRafId = null;
  let beamLastTick = 0;

  const SVG_NS = 'http://www.w3.org/2000/svg';

  function quickMediaStatusLine(doc, found) {
    try {
      const videos = Array.from((doc || document).querySelectorAll('video, audio')).slice(0, 3);
      const adShowing = (doc || document).querySelectorAll(
        '.ad-showing, .ytp-ad-player-overlay, [class*="ad-interrupting"]'
      ).length > 0;
      let skipRef = null;
      let skipLabel = '';
      if (Array.isArray(found)) {
        for (let i = 0; i < found.length; i += 1) {
          const f = found[i];
          if (!f || !f.interactive) continue;
          const low = (f.label || '').toLowerCase();
          if (low === 'skip' || low.includes('skip ad') || low.includes('skip ads')) {
            skipRef = '@' + getStableRef(f.el);
            skipLabel = f.label;
            break;
          }
        }
      }
      if (videos.length === 0 && !adShowing && !skipRef) return '';
      const parts = [];
      if (videos.length > 0) {
        const v = videos[0];
        const ct = Number.isFinite(v.currentTime) ? (Math.round(v.currentTime * 10) / 10) : 0;
        const dur = Number.isFinite(v.duration) ? (Math.round(v.duration * 10) / 10) : '?';
        const vol = Number.isFinite(v.volume) ? (Math.round(v.volume * 100) / 100) : 1;
        parts.push(
          'Media[' + v.tagName.toLowerCase() + ']: ' + (v.paused ? 'PAUSED' : 'PLAYING')
          + ' muted=' + Boolean(v.muted) + ' vol=' + vol + ' t=' + ct + '/' + dur + 's'
        );
      }
      if (adShowing) parts.push('[AD_SHOWING]');
      if (skipRef) parts.push('[SKIP_AVAILABLE: ' + skipRef + ' "' + cleanText(skipLabel, 30) + '"]');
      return parts.join(' ');
    } catch (_) {
      return '';
    }
  }

  function svgEl(tag, attrs) {
    const node = document.createElementNS(SVG_NS, tag);
    if (attrs) {
      for (const k of Object.keys(attrs)) {
        node.setAttribute(k, String(attrs[k]));
      }
    }
    return node;
  }

  // Zero-innerHTML TrustedHTML-compliant SVG builder for all 7 ful1e5/Bibata_Cursor presets.
  function createBibataSvgElement(styleId, mode, sizePx) {
    const preset = BIBATA_PRESETS[styleId] || BIBATA_PRESETS.bibata_modern_classic;
    const body = preset.body === 'theme_accent' ? (overlayState.theme.accent || '#ea5829') : preset.body;
    const outline = preset.outline;
    const watch = preset.accent;
    const sz = Math.max(18, Math.min(48, Number(sizePx) || 26));
    const svg = svgEl('svg', {
      width: sz,
      height: sz,
      viewBox: '0 0 32 32',
      fill: 'none',
    });
    svg.style.cssText = 'display:block;filter:drop-shadow(0 3px 6px rgba(0,0,0,0.48));';

    if (mode === 'text') {
      svg.appendChild(svgEl('path', {
        d: 'M12 5h8M12 27h8M16 5v22',
        stroke: outline,
        'stroke-width': '5',
        'stroke-linecap': 'round',
      }));
      svg.appendChild(svgEl('path', {
        d: 'M12 5h8M12 27h8M16 5v22',
        stroke: body,
        'stroke-width': '2.4',
        'stroke-linecap': 'round',
      }));
      return svg;
    }
    if (mode === 'pointer') {
      svg.appendChild(svgEl('path', {
        d: 'M13 5.5a2 2 0 0 1 4 0v8.2l1.2-.5a2 2 0 0 1 2.7 1.2l.4 1.1 1.1-.3a2 2 0 0 1 2.5 1.8l.4 4.8c.2 3.1-2.2 5.7-5.3 5.7h-4.6c-2.5 0-4.7-1.4-5.8-3.6l-2.6-5.2a2 2 0 0 1 3.3-2.1l2.7 2.5V5.5z',
        fill: body,
        stroke: outline,
        'stroke-width': '2.2',
        'stroke-linejoin': 'round',
      }));
      return svg;
    }
    const arrowPath = preset.shape === 'original'
      ? 'M6 4 L6 25.5 L12.2 20.2 L16.2 28.2 L19.4 26.6 L15.5 18.8 L23.5 18.4 Z'
      : 'M6.8 5.2 C6.8 4.1 8.1 3.5 8.9 4.2 L23.6 16.9 C24.5 17.7 24.0 19.2 22.8 19.3 L15.9 19.8 L19.2 26.2 C19.6 27.0 19.3 28.0 18.5 28.4 L16.6 29.3 C15.8 29.7 14.8 29.4 14.4 28.6 L11.2 22.1 L8.5 25.1 C7.7 26.0 6.8 25.5 6.8 24.3 Z';
    svg.appendChild(svgEl('path', {
      d: arrowPath,
      fill: body,
      stroke: outline,
      'stroke-width': '2.1',
      'stroke-linejoin': preset.shape === 'original' ? 'miter' : 'round',
    }));
    if (mode === 'wait') {
      svg.appendChild(svgEl('circle', {
        cx: '23',
        cy: '23',
        r: '6',
        fill: outline,
        stroke: body,
        'stroke-width': '1.6',
      }));
      const spin = svgEl('circle', {
        cx: '23',
        cy: '23',
        r: '3.2',
        fill: 'none',
        stroke: watch,
        'stroke-width': '2',
        'stroke-dasharray': '10 10',
      });
      spin.appendChild(svgEl('animateTransform', {
        attributeName: 'transform',
        type: 'rotate',
        from: '0 23 23',
        to: '360 23 23',
        dur: '0.9s',
        repeatCount: 'indefinite',
      }));
      svg.appendChild(spin);
    }
    return svg;
  }

  function renderCursorInto(container, styleId, mode, sizePx) {
    if (!container) return;
    const svg = createBibataSvgElement(styleId, mode, sizePx);
    if (typeof container.replaceChildren === 'function') {
      container.replaceChildren(svg);
    } else {
      while (container.firstChild) container.removeChild(container.firstChild);
      container.appendChild(svg);
    }
  }

  function parseHexToRgb(hex) {
    const clean = String(hex || '').trim().replace('#', '');
    if (clean.length === 3) {
      return [
        parseInt(clean[0] + clean[0], 16) || 234,
        parseInt(clean[1] + clean[1], 16) || 88,
        parseInt(clean[2] + clean[2], 16) || 41,
      ];
    }
    if (clean.length >= 6) {
      const r = parseInt(clean.slice(0, 2), 16);
      const g = parseInt(clean.slice(2, 4), 16);
      const b = parseInt(clean.slice(4, 6), 16);
      if (Number.isFinite(r) && Number.isFinite(g) && Number.isFinite(b)) return [r, g, b];
    }
    return [234, 88, 41];
  }

  function clampByte(n) {
    return Math.max(0, Math.min(255, Math.round(n)));
  }

  function resolveBeamRgbPalette() {
    const v = String(overlayState.beam_color_variant || 'theme_accent').toLowerCase();
    if (v !== 'theme_accent' && BEAM_RGB_PALETTES[v]) return BEAM_RGB_PALETTES[v];
    const [r, g, b] = parseHexToRgb((overlayState.theme && overlayState.theme.accent) || '#ea5829');
    // Synthesize 9 rich organic shades around Zenko's active theme accent (soft highlight + deep tone).
    const lift = (k) => [clampByte(r + (255 - r) * k), clampByte(g + (255 - g) * k), clampByte(b + (255 - b) * k)];
    const dim = (k) => [clampByte(r * k), clampByte(g * k), clampByte(b * k)];
    return [
      [r, g, b], lift(0.28), dim(0.86), lift(0.18), [r, g, b],
      lift(0.38), dim(0.92), lift(0.14), lift(0.24),
    ];
  }

  function rgbStr(rgb, alpha) {
    return alpha === undefined
      ? ('rgb(' + rgb[0] + ',' + rgb[1] + ',' + rgb[2] + ')')
      : ('rgba(' + rgb[0] + ',' + rgb[1] + ',' + rgb[2] + ',' + alpha + ')');
  }

  function buildOrganicBlobsBg(palette, opts = {}) {
    const animated = Boolean(opts.animated);
    const scale = opts.scale || 1;
    const alphaExpr = opts.alphaExpr || null;
    const alphaNum = opts.alphaNum;
    return AURA_BLOBS.map((b, idx) => {
      const rgb = palette[idx % palette.length];
      const w = Math.round(b.w * scale);
      const h = Math.round(b.h * scale);
      const col = alphaExpr
        ? ('rgba(' + rgb[0] + ',' + rgb[1] + ',' + rgb[2] + ', calc(' + alphaExpr + ' * var(--zb-bop-' + b.quad + ', 1)))')
        : (alphaNum !== undefined ? rgbStr(rgb, alphaNum) : rgbStr(rgb));
      if (animated) {
        return 'radial-gradient(ellipse calc(' + w + 'px * var(--zb-bw' + b.region + ', 1)) calc(' + h + 'px * var(--zb-bh' + b.region + ', 1)) at calc(' + b.x + ' + var(--zb-bx' + b.region + ', 0px)) calc(' + b.y + ' + var(--zb-by' + b.region + ', 0px)), ' + col + ', transparent 72%)';
      }
      return 'radial-gradient(ellipse ' + w + 'px ' + h + 'px at ' + b.x + ' ' + b.y + ', ' + col + ', transparent 72%)';
    }).join(', ');
  }

  function buildLineBlobsBg(palette, alpha) {
    const offsets = [0, 72, -68, -110, 102, 42, -42, 134, -134];
    const widths = [110, 92, 98, 86, 82, 106, 90, 76, 72];
    const heights = [62, 54, 48, 58, 52, 44, 40, 48, 52];
    return offsets.map((ox, idx) => {
      const rgb = palette[idx % palette.length];
      const shift = ox === 0 ? '' : (ox > 0 ? (' + ' + ox + 'px') : (' - ' + Math.abs(ox) + 'px'));
      return 'radial-gradient(ellipse calc(' + widths[idx] + 'px * var(--zb-w, 1)) calc(' + heights[idx] + 'px * var(--zb-h, 1)) at calc(var(--zb-x, 0.5) * 100%' + shift + ') calc(100% + 4px), ' + rgbStr(rgb, alpha) + ', transparent 74%)';
    }).join(', ');
  }

  // Authentic Libraries.dev `border-beam` 3-layer organic aura CSS (soft inward-bleeding 9-blob glow
  // + delicate 1.5px specular hairline + blurred atmospheric bloom). Zero `@property` inside Shadow DOM:
  // animated cleanly at 30fps via `syncBeamAnimator()` on `els.beam` across WebKit2GTK, Chromium & Firefox!
  function buildOverlayCss() {
    const t = overlayState.theme || {};
    const bg = t.bg || '#0a0a0b';
    const surface = t.surface || '#141417';
    const border = t.border || '#26262b';
    const text = t.text || '#f5f5f6';
    const muted = t.muted || '#a1a1aa';
    const accent = t.accent || '#ea5829';
    const palette = resolveBeamRgbPalette();
    const c0 = rgbStr(palette[0]);
    const c1 = rgbStr(palette[1]);
    const c2 = rgbStr(palette[2]);
    const c3 = rgbStr(palette[4]);
    const variant = String(overlayState.beam_color_variant || 'theme_accent').toLowerCase();
    const isMonoOrTheme = variant === 'mono' || variant === 'theme_accent';
    const strength = Math.max(0.1, Math.min(1, Number(overlayState.beam_strength ?? 0.75)));
    const style = String(overlayState.beam_style || 'aura').toLowerCase();
    const beamActive = Boolean(overlayState.beam_enabled && overlayState.active && !overlayState.paused && style !== 'none');
    const pos = String(overlayState.floating_menu_position || 'bottom-center');
    const posCss = pos === 'bottom-right'
      ? 'bottom:14px;right:14px;'
      : pos === 'top-right'
        ? 'top:14px;right:14px;'
        : pos === 'bottom-left'
          ? 'bottom:14px;left:14px;'
          : 'bottom:14px;left:50%;transform:translateX(-50%);';

    const hueFilter = isMonoOrTheme
      ? 'brightness(1.22) saturate(1.18)'
      : 'hue-rotate(var(--zb-hue, 0deg)) brightness(1.28) saturate(1.24)';

    const sweepMask = 'conic-gradient(from var(--zb-angle, 0deg), transparent 0%, transparent 24%, rgba(255,255,255,0.14) 33%, rgba(255,255,255,0.45) 42%, white 52%, white 78%, rgba(255,255,255,0.45) 86%, rgba(255,255,255,0.14) 93%, transparent 98%, transparent 100%)';
    const whiteCrest = 'conic-gradient(from var(--zb-angle, 0deg), transparent 0%, transparent 56%, rgba(255,255,255,0.06) 61%, rgba(255,255,255,0.28) 66%, rgba(255,255,255,0.82) 70%, rgba(255,255,255,0.28) 74%, rgba(255,255,255,0.06) 79%, transparent 84%)';
    const edgeFadeMask = (px) => 'linear-gradient(white, transparent ' + px + 'px, transparent calc(100% - ' + px + 'px), white), linear-gradient(to right, white, transparent ' + px + 'px, transparent calc(100% - ' + px + 'px), white)';

    let beamRules = '';
    if (style === 'aura' || style === 'pulse-inner' || style === 'pulse-outside') {
      const isOut = style === 'pulse-outside';
      const isAura = style === 'aura';
      const fadePx = isAura ? 60 : isOut ? 52 : 42;
      const bloomBlur = isAura ? 10 : isOut ? 12 : 8;
      const innerScale = isAura ? 1.25 : isOut ? 1.2 : 1.05;
      const innerOp = (strength * (isAura ? 0.72 : isOut ? 0.62 : 0.56)).toFixed(2);
      const strokeOp = (strength * (isAura ? 0.62 : isOut ? 0.88 : 0.85)).toFixed(2);
      const bloomOp = (strength * (isAura ? 0.75 : isOut ? 0.68 : 0.58)).toFixed(2);
      const innerBg = buildOrganicBlobsBg(palette, { animated: true, scale: innerScale, alphaExpr: '0.68' });
      const strokeBg = buildOrganicBlobsBg(palette, { animated: true, scale: 1.0, alphaExpr: '0.96' });
      const bloomBg = buildOrganicBlobsBg(palette, { animated: true, scale: 1.35, alphaExpr: '0.78' });
      beamRules = ''
        + '.zb-beam-inner { box-sizing:border-box; position:fixed; inset:0; background:' + innerBg + ';'
        + ' -webkit-mask-image:' + edgeFadeMask(fadePx) + '; -webkit-mask-composite:source-over;'
        + ' mask-image:' + edgeFadeMask(fadePx) + '; mask-composite:add;'
        + ' filter:' + hueFilter + '; opacity:' + innerOp + '; }\n'
        + '.zb-beam-stroke { box-sizing:border-box; position:fixed; inset:0; padding:' + (isAura ? '1.5px' : '2px') + ';'
        + ' background:' + strokeBg + ';'
        + ' -webkit-mask:linear-gradient(#fff 0 0) content-box, linear-gradient(#fff 0 0) border-box;'
        + ' -webkit-mask-clip:content-box, border-box; -webkit-mask-origin:content-box, border-box;'
        + ' -webkit-mask-composite:xor;'
        + ' mask:linear-gradient(#fff 0 0) content-box, linear-gradient(#fff 0 0) border-box;'
        + ' mask-clip:content-box, border-box; mask-origin:content-box, border-box; mask-composite:exclude;'
        + ' filter:' + hueFilter + '; opacity:' + strokeOp + '; }\n'
        + '.zb-beam-bloom { box-sizing:border-box; position:fixed; inset:0; padding:4px;'
        + ' background:' + bloomBg + ';'
        + ' -webkit-mask-image:' + edgeFadeMask(fadePx + 18) + '; -webkit-mask-composite:source-over;'
        + ' mask-image:' + edgeFadeMask(fadePx + 18) + '; mask-composite:add;'
        + ' filter:blur(' + bloomBlur + 'px) ' + hueFilter + '; opacity:' + bloomOp + '; }\n';
    } else if (style === 'md' || style === 'sm') {
      const isSm = style === 'sm';
      const fadePx = isSm ? 26 : 42;
      const innerBg = buildOrganicBlobsBg(palette, { animated: false, scale: isSm ? 0.85 : 1.05, alphaNum: 0.52 });
      const strokeBg = whiteCrest + ', ' + buildOrganicBlobsBg(palette, { animated: false, scale: 1.0 });
      beamRules = ''
        + '.zb-beam-inner { box-sizing:border-box; position:fixed; inset:0; background:' + innerBg + ';'
        + ' box-shadow:inset 0 0 12px 1px rgba(255,255,255,0.18);'
        + ' -webkit-mask-image:' + sweepMask + ', ' + edgeFadeMask(fadePx) + ';'
        + ' -webkit-mask-composite:source-in, source-over;'
        + ' mask-image:' + sweepMask + ', ' + edgeFadeMask(fadePx) + ';'
        + ' mask-composite:intersect, add;'
        + ' filter:' + hueFilter + '; opacity:' + (strength * (isSm ? 0.45 : 0.62)).toFixed(2) + '; }\n'
        + '.zb-beam-stroke { box-sizing:border-box; position:fixed; inset:0; padding:' + (isSm ? '1.5px' : '2px') + ';'
        + ' background:' + strokeBg + ';'
        + ' -webkit-mask:' + sweepMask + ', linear-gradient(#fff 0 0) content-box, linear-gradient(#fff 0 0) border-box;'
        + ' -webkit-mask-clip:border-box, content-box, border-box; -webkit-mask-origin:border-box, content-box, border-box;'
        + ' -webkit-mask-composite:source-in, xor;'
        + ' mask:' + sweepMask + ', linear-gradient(#fff 0 0) content-box, linear-gradient(#fff 0 0) border-box;'
        + ' mask-clip:border-box, content-box, border-box; mask-origin:border-box, content-box, border-box;'
        + ' mask-composite:intersect, exclude;'
        + ' filter:' + hueFilter + '; opacity:' + (strength * 0.88).toFixed(2) + '; }\n'
        + '.zb-beam-bloom { box-sizing:border-box; position:fixed; inset:0; padding:3px;'
        + ' background:' + whiteCrest + ', ' + buildOrganicBlobsBg(palette, { animated: false, scale: 1.15, alphaNum: 0.72 }) + ';'
        + ' -webkit-mask:linear-gradient(#fff 0 0) content-box, linear-gradient(#fff 0 0) border-box;'
        + ' -webkit-mask-clip:content-box, border-box; -webkit-mask-origin:content-box, border-box;'
        + ' -webkit-mask-composite:xor;'
        + ' mask:linear-gradient(#fff 0 0) content-box, linear-gradient(#fff 0 0) border-box;'
        + ' mask-clip:content-box, border-box; mask-origin:content-box, border-box; mask-composite:exclude;'
        + ' filter:blur(' + (isSm ? 7 : 10) + 'px) ' + hueFilter + '; opacity:' + (strength * 0.56).toFixed(2) + '; }\n';
    } else if (style === 'line') {
      const lineInnerBg = buildLineBlobsBg(palette, 0.56);
      const lineStrokeBg = 'radial-gradient(ellipse calc(68px * var(--zb-w, 1)) calc(32px * var(--zb-h, 1)) at calc(var(--zb-x, 0.5) * 100%) calc(100% + 2px), rgba(255,255,255,0.62) 0%, rgba(255,255,255,0.18) 38%, transparent 72%), ' + buildLineBlobsBg(palette, 0.95);
      const lineMask = 'radial-gradient(ellipse calc(220px * var(--zb-w, 1)) calc(120px * var(--zb-h, 1)) at calc(var(--zb-x, 0.5) * 100%) 100%, white 0%, rgba(255,255,255,0.5) 48%, transparent 100%)';
      beamRules = ''
        + '.zb-beam-inner { box-sizing:border-box; position:fixed; inset:0; background:' + lineInnerBg + ';'
        + ' -webkit-mask-image:' + lineMask + '; mask-image:' + lineMask + ';'
        + ' filter:' + hueFilter + '; opacity:calc(var(--zb-edge, 1) * ' + (strength * 0.78).toFixed(2) + '); }\n'
        + '.zb-beam-stroke { box-sizing:border-box; position:fixed; left:0; right:0; bottom:0; height:2.5px;'
        + ' background:' + lineStrokeBg + ';'
        + ' filter:' + hueFilter + '; opacity:calc(var(--zb-edge, 1) * ' + (strength * 0.95).toFixed(2) + '); }\n'
        + '.zb-beam-bloom { box-sizing:border-box; position:fixed; left:0; right:0; bottom:0; height:72px;'
        + ' background:' + lineInnerBg + ';'
        + ' -webkit-mask-image:' + lineMask + '; mask-image:' + lineMask + ';'
        + ' filter:blur(14px) ' + hueFilter + '; opacity:calc(var(--zb-edge, 1) * ' + (strength * 0.72).toFixed(2) + '); }\n';
    } else if (style === 'orbit') {
      const orbitMask = 'conic-gradient(from var(--zb-angle, 0deg), transparent 0deg, rgba(255,255,255,0.85) 26deg, white 48deg, transparent 86deg, transparent 180deg, rgba(255,255,255,0.85) 206deg, white 228deg, transparent 266deg, transparent 360deg)';
      const orbitBg = buildOrganicBlobsBg(palette, { animated: false, scale: 1.15 });
      beamRules = ''
        + '.zb-beam-inner { box-sizing:border-box; position:fixed; inset:0; background:' + orbitBg + ';'
        + ' -webkit-mask-image:' + orbitMask + ', ' + edgeFadeMask(40) + ';'
        + ' -webkit-mask-composite:source-in, source-over;'
        + ' mask-image:' + orbitMask + ', ' + edgeFadeMask(40) + ';'
        + ' mask-composite:intersect, add;'
        + ' filter:' + hueFilter + '; opacity:' + (strength * 0.58).toFixed(2) + '; }\n'
        + '.zb-beam-stroke { box-sizing:border-box; position:fixed; inset:0; padding:2px; background:' + orbitBg + ';'
        + ' -webkit-mask:' + orbitMask + ', linear-gradient(#fff 0 0) content-box, linear-gradient(#fff 0 0) border-box;'
        + ' -webkit-mask-clip:border-box, content-box, border-box; -webkit-mask-origin:border-box, content-box, border-box;'
        + ' -webkit-mask-composite:source-in, xor;'
        + ' mask:' + orbitMask + ', linear-gradient(#fff 0 0) content-box, linear-gradient(#fff 0 0) border-box;'
        + ' mask-clip:border-box, content-box, border-box; mask-origin:border-box, content-box, border-box;'
        + ' mask-composite:intersect, exclude;'
        + ' filter:' + hueFilter + '; opacity:' + (strength * 0.9).toFixed(2) + '; }\n'
        + '.zb-beam-bloom { box-sizing:border-box; position:fixed; inset:0; padding:4px; background:' + orbitBg + ';'
        + ' -webkit-mask:' + orbitMask + ', linear-gradient(#fff 0 0) content-box, linear-gradient(#fff 0 0) border-box;'
        + ' -webkit-mask-clip:border-box, content-box, border-box; -webkit-mask-origin:border-box, content-box, border-box;'
        + ' -webkit-mask-composite:source-in, xor;'
        + ' mask:' + orbitMask + ', linear-gradient(#fff 0 0) content-box, linear-gradient(#fff 0 0) border-box;'
        + ' mask-clip:border-box, content-box, border-box; mask-origin:border-box, content-box, border-box;'
        + ' mask-composite:intersect, exclude;'
        + ' filter:blur(12px) ' + hueFilter + '; opacity:' + (strength * 0.65).toFixed(2) + '; }\n';
    } else if (style === 'corners') {
      const cornerGrad = ''
        + 'linear-gradient(' + c0 + ',' + c0 + ') left top/42px 3.5px no-repeat,'
        + 'linear-gradient(' + c0 + ',' + c0 + ') left top/3.5px 42px no-repeat,'
        + 'linear-gradient(' + c1 + ',' + c1 + ') right top/42px 3.5px no-repeat,'
        + 'linear-gradient(' + c1 + ',' + c1 + ') right top/3.5px 42px no-repeat,'
        + 'linear-gradient(' + c2 + ',' + c2 + ') left bottom/42px 3.5px no-repeat,'
        + 'linear-gradient(' + c2 + ',' + c2 + ') left bottom/3.5px 42px no-repeat,'
        + 'linear-gradient(' + c3 + ',' + c3 + ') right bottom/42px 3.5px no-repeat,'
        + 'linear-gradient(' + c3 + ',' + c3 + ') right bottom/3.5px 42px no-repeat';
      beamRules = ''
        + '.zb-beam-inner { box-sizing:border-box; position:fixed; inset:0; pointer-events:none;'
        + ' background:radial-gradient(ellipse 140px 90px at 0% 0%, ' + rgbStr(palette[0], 0.22) + ', transparent 70%),'
        + ' radial-gradient(ellipse 140px 90px at 100% 0%, ' + rgbStr(palette[1], 0.22) + ', transparent 70%),'
        + ' radial-gradient(ellipse 140px 90px at 0% 100%, ' + rgbStr(palette[2], 0.22) + ', transparent 70%),'
        + ' radial-gradient(ellipse 140px 90px at 100% 100%, ' + rgbStr(palette[4], 0.22) + ', transparent 70%);'
        + ' opacity:' + (strength * 0.72).toFixed(2) + '; animation:zb-breathe 2.2s ease-in-out infinite; }\n'
        + '.zb-beam-stroke { box-sizing:border-box; position:fixed; inset:8px; background:' + cornerGrad + ';'
        + ' filter:drop-shadow(0 0 10px ' + c0 + '); animation:zb-breathe 2.2s ease-in-out infinite; }\n'
        + '.zb-beam-bloom { display:none; }\n';
    }

    return ''
      + '@keyframes zb-breathe { 0%,100% { opacity: ' + (strength * 0.5).toFixed(2) + '; } 50% { opacity: ' + strength.toFixed(2) + '; } }\n'
      + '@keyframes zb-ripple { 0% { transform: translate(-50%,-50%) scale(0.25); opacity: 0.92; } 100% { transform: translate(-50%,-50%) scale(2.6); opacity: 0; } }\n'
      + '@keyframes zb-dot { 0%,100% { opacity: 1; } 50% { opacity: 0.35; } }\n'
      + '.zb-root { box-sizing:border-box; position:fixed; inset:0; pointer-events:none; z-index:2147483646; font-family:ui-sans-serif,system-ui,-apple-system,sans-serif; contain:layout style; }\n'
      + '.zb-beam { box-sizing:border-box; position:fixed; inset:0; pointer-events:none; opacity:' + (beamActive ? '1' : '0') + '; transition:opacity 280ms ease; contain:strict; will-change:opacity; }\n'
      + beamRules
      + '.zb-cursor-wrap { position:fixed; left:-4px; top:-3px; pointer-events:none; will-change:transform; transition:transform 260ms cubic-bezier(0.22,1,0.36,1), opacity 220ms ease; opacity:0; z-index:2147483647; }\n'
      + '.zb-cursor-wrap.visible { opacity:1; }\n'
      + '.zb-cursor-svg { transition:transform 110ms ease; transform-origin:4px 4px; }\n'
      + '.zb-cursor-wrap.clicking .zb-cursor-svg { transform:scale(0.84); }\n'
      + '.zb-cursor-tag { position:absolute; left:24px; top:20px; white-space:nowrap; background:' + bg + '; color:' + text + ';'
      + ' border:1px solid ' + accent + '; border-radius:999px; padding:2px 8px; font:600 10.5px/1.3 ui-monospace,SFMono-Regular,Menlo,monospace;'
      + ' box-shadow:0 4px 14px rgba(0,0,0,0.45); opacity:0; transition:opacity 180ms ease; }\n'
      + '.zb-cursor-tag.show { opacity:1; }\n'
      + '.zb-ripple { position:fixed; width:18px; height:18px; border-radius:999px; border:2px solid ' + accent + ';'
      + ' box-shadow:0 0 14px ' + accent + '; pointer-events:none; animation:zb-ripple 440ms cubic-bezier(0.2,0.8,0.2,1) forwards; }\n'
      + '.zb-menu { position:fixed; ' + posCss + ' pointer-events:auto; display:flex; align-items:center; gap:6px;'
      + ' background:' + bg + '; color:' + text + '; border:1px solid ' + border + '; border-radius:999px;'
      + ' padding:5px 10px; box-shadow:0 10px 30px rgba(0,0,0,0.52); font-size:11.5px; backdrop-filter:blur(10px);'
      + ' transition:opacity 200ms ease, transform 200ms ease; }\n'
      + '.zb-menu.hidden { opacity:0; pointer-events:none; transform:translateY(8px); }\n'
      + '.zb-dot { width:7px; height:7px; border-radius:999px; background:' + accent + '; animation:zb-dot 1.4s ease-in-out infinite; flex-shrink:0; }\n'
      + '.zb-dot.paused { background:' + muted + '; animation:none; }\n'
      + '.zb-status { max-width:220px; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; font:500 11px/1.2 ui-monospace,SFMono-Regular,Menlo,monospace; color:' + text + '; }\n'
      + '.zb-sep { width:1px; height:13px; background:' + border + '; }\n'
      + '.zb-btn { appearance:none; border:1px solid ' + border + '; background:' + surface + '; color:' + text + ';'
      + ' border-radius:999px; padding:2px 8px; font:500 10.5px/1.3 ui-sans-serif,system-ui,sans-serif; cursor:pointer; }\n'
      + '.zb-btn:hover { border-color:' + accent + '; color:' + accent + '; }\n'
      + '.zb-btn.active { background:' + accent + '; color:' + bg + '; border-color:' + accent + '; }\n'
      + '.zb-btn-x { padding:2px 6px; color:' + muted + '; background:transparent; border-color:transparent; }\n'
      + '.zb-btn-x:hover { color:' + text + '; }\n';
  }

  function stopBeamAnimator() {
    if (beamRafId !== null) {
      cancelAnimationFrame(beamRafId);
      beamRafId = null;
    }
  }

  // Lightweight 30fps Libraries.dev oscillator driver — drives organic breathing, hue cycling,
  // conic sweep, and line travel directly via CSS custom properties (works inside Shadow DOM on all engines!).
  function syncBeamAnimator() {
    const style = String(overlayState.beam_style || 'aura').toLowerCase();
    const shouldRun = Boolean(
      overlayEls
      && overlayEls.beam
      && overlayHost
      && overlayHost.isConnected
      && !overlayHiddenForCapture
      && overlayState.beam_enabled
      && overlayState.active
      && !overlayState.paused
      && style !== 'none'
      && style !== 'corners'
    );
    if (!shouldRun) {
      stopBeamAnimator();
      return;
    }
    if (beamRafId !== null) return;
    const osc = (phase) => (1 - Math.cos(Math.PI * 2 * phase)) * 0.5;
    const tick = (now) => {
      if (!overlayEls || !overlayEls.beam || !overlayHost || !overlayHost.isConnected || overlayHiddenForCapture || !overlayState.beam_enabled || !overlayState.active || overlayState.paused) {
        beamRafId = null;
        return;
      }
      beamRafId = requestAnimationFrame(tick);
      if (document.hidden) return;
      const activeVideo = document.querySelector('video');
      const minFrameMs = activeVideo && !activeVideo.paused ? 66 : 33;
      if (now - beamLastTick < minFrameMs) return;
      beamLastTick = now;
      const t = now / 1000;
      const st = String(overlayState.beam_style || 'aura').toLowerCase();
      const el = overlayEls.beam.style;
      if (st === 'aura' || st === 'pulse-inner' || st === 'pulse-outside') {
        const sp = 0.28;
        const dr = st === 'pulse-outside' ? 20 : 34;
        const op = 0.46;
        const bs = st === 'pulse-outside' ? 2.3 : 2.1;
        const ss = 2.8;
        el.setProperty('--zb-bw1', (1 - sp + 2.1 * sp * osc(t / (ss * 0.9))).toFixed(3));
        el.setProperty('--zb-bh1', (1 + 0.9 * sp - 1.75 * sp * osc(t / (ss * 1.26))).toFixed(3));
        el.setProperty('--zb-bx1', (-dr + 1.9 * dr * osc(t / (bs * 1.6))).toFixed(1) + 'px');
        el.setProperty('--zb-by1', (0.55 * dr - 1.25 * dr * osc(t / (bs * 1.6))).toFixed(1) + 'px');
        el.setProperty('--zb-bw2', (1 + sp - 1.85 * sp * osc(t / (ss * 1.1))).toFixed(3));
        el.setProperty('--zb-bh2', (1 - 0.8 * sp + 1.85 * sp * osc(t / (ss * 0.81))).toFixed(3));
        el.setProperty('--zb-bx2', (0.8 * dr - 1.7 * dr * osc(t / (bs * 1.88))).toFixed(1) + 'px');
        el.setProperty('--zb-by2', (-dr + 1.65 * dr * osc(t / (bs * 1.88))).toFixed(1) + 'px');
        el.setProperty('--zb-bw3', (1 - 0.6 * sp + 1.75 * sp * osc(t / (ss * 0.98))).toFixed(3));
        el.setProperty('--zb-bh3', (1 + 0.75 * sp - 1.75 * sp * osc(t / (ss * 1.4))).toFixed(3));
        el.setProperty('--zb-bx3', (-0.6 * dr + 1.6 * dr * osc(t / (bs * 1.45))).toFixed(1) + 'px');
        el.setProperty('--zb-by3', (-0.85 * dr + 1.3 * dr * osc(t / (bs * 1.45))).toFixed(1) + 'px');
        el.setProperty('--zb-bop-tl', (1 - op + op * osc(t / bs)).toFixed(3));
        el.setProperty('--zb-bop-tr', (1 - op + op * osc((t - bs * 0.28) / (bs * 1.32))).toFixed(3));
        el.setProperty('--zb-bop-bl', (1 - op + op * osc((t - bs * 0.55) / (bs * 0.84))).toFixed(3));
        el.setProperty('--zb-bop-br', (1 - op + op * osc((t - bs * 0.83) / (bs * 1.58))).toFixed(3));
        el.setProperty('--zb-hue', (((t / 16) % 1) * 360).toFixed(1) + 'deg');
      } else if (st === 'line') {
        const p = (t / 3.1) % 1;
        const x = 0.06 + 0.88 * p;
        const edge = p < 0.12 ? 0 : p < 0.3 ? (p - 0.12) / 0.18 : p > 0.88 ? 0 : p > 0.7 ? (0.88 - p) / 0.18 : 1;
        const w = 0.55 + 0.95 * Math.sin(Math.PI * p);
        const h = 0.82 + 0.45 * osc(t / 3.9);
        el.setProperty('--zb-x', x.toFixed(4));
        el.setProperty('--zb-w', w.toFixed(3));
        el.setProperty('--zb-h', h.toFixed(3));
        el.setProperty('--zb-edge', edge.toFixed(3));
        el.setProperty('--zb-hue', (-14 + 28 * osc(t / 10)).toFixed(1) + 'deg');
      } else {
        const dur = st === 'orbit' ? 2.1 : st === 'sm' ? 1.96 : 2.25;
        el.setProperty('--zb-angle', (((t / dur) % 1) * 360).toFixed(1) + 'deg');
        el.setProperty('--zb-hue', (-28 + 56 * osc(t / 12)).toFixed(1) + 'deg');
      }
    };
    beamRafId = requestAnimationFrame(tick);
  }

  function ensureOverlay() {
    try {
      if (!document.documentElement) return null;
      if (overlayHost && overlayHost.isConnected && overlayEls) return overlayEls;
      const prev = document.getElementById('__zbrowser_overlay_host');
      if (prev) prev.remove();
      overlayHost = document.createElement('div');
      overlayHost.id = '__zbrowser_overlay_host';
      overlayHost.style.cssText = 'position:fixed;inset:0;pointer-events:none;z-index:2147483647;';
      overlayShadow = overlayHost.attachShadow({ mode: 'open' });

      const styleEl = document.createElement('style');
      styleEl.textContent = buildOverlayCss();
      const root = document.createElement('div');
      root.className = 'zb-root';

      const beam = document.createElement('div');
      beam.className = 'zb-beam';
      const beamInner = document.createElement('div');
      beamInner.className = 'zb-beam-inner';
      const beamStroke = document.createElement('div');
      beamStroke.className = 'zb-beam-stroke';
      const beamBloom = document.createElement('div');
      beamBloom.className = 'zb-beam-bloom';
      beam.appendChild(beamInner);
      beam.appendChild(beamStroke);
      beam.appendChild(beamBloom);

      const cursorWrap = document.createElement('div');
      cursorWrap.className = 'zb-cursor-wrap';
      cursorWrap.style.transform = 'translate3d(' + overlayState.cursorX + 'px,' + overlayState.cursorY + 'px,0)';
      const cursorSvg = document.createElement('div');
      cursorSvg.className = 'zb-cursor-svg';
      renderCursorInto(cursorSvg, overlayState.cursor_style, overlayState.cursorMode, overlayState.cursor_size_px);
      const cursorTag = document.createElement('div');
      cursorTag.className = 'zb-cursor-tag';
      cursorWrap.appendChild(cursorSvg);
      cursorWrap.appendChild(cursorTag);

      const menu = document.createElement('div');
      menu.className = 'zb-menu' + ((!overlayState.floating_menu_enabled || overlayState.menuHidden) ? ' hidden' : '');
      const dot = document.createElement('span');
      dot.className = 'zb-dot' + (overlayState.paused ? ' paused' : '');
      const status = document.createElement('span');
      status.className = 'zb-status';
      status.textContent = overlayState.lastStatus || 'Zenko Active';
      const sep = document.createElement('span');
      sep.className = 'zb-sep';
      const pauseBtn = document.createElement('button');
      pauseBtn.type = 'button';
      pauseBtn.className = 'zb-btn' + (overlayState.paused ? ' active' : '');
      pauseBtn.textContent = overlayState.paused ? 'Resume' : 'Pause';
      pauseBtn.addEventListener('click', (ev) => {
        ev.stopPropagation();
        overlayState.paused = !overlayState.paused;
        window.__zbrowser_takeover = overlayState.paused;
        syncOverlayVisuals();
      });
      const marksBtn = document.createElement('button');
      marksBtn.type = 'button';
      marksBtn.className = 'zb-btn' + (overlayState.marksOn ? ' active' : '');
      marksBtn.textContent = 'Page Agent';
      marksBtn.addEventListener('click', (ev) => {
        ev.stopPropagation();
        overlayState.marksOn = !overlayState.marksOn;
        pageAgentHighlight(overlayState.marksOn);
        syncOverlayVisuals();
      });
      const hideBtn = document.createElement('button');
      hideBtn.type = 'button';
      hideBtn.className = 'zb-btn zb-btn-x';
      hideBtn.textContent = '×';
      hideBtn.title = 'Hide floating bar';
      hideBtn.addEventListener('click', (ev) => {
        ev.stopPropagation();
        overlayState.menuHidden = true;
        syncOverlayVisuals();
      });

      menu.appendChild(dot);
      menu.appendChild(status);
      menu.appendChild(sep);
      menu.appendChild(pauseBtn);
      menu.appendChild(marksBtn);
      menu.appendChild(hideBtn);

      root.appendChild(beam);
      root.appendChild(cursorWrap);
      root.appendChild(menu);
      overlayShadow.appendChild(styleEl);
      overlayShadow.appendChild(root);
      document.documentElement.appendChild(overlayHost);

      overlayEls = { styleEl, root, beam, cursorWrap, cursorSvg, cursorTag, menu, dot, status, pauseBtn, marksBtn };
      return overlayEls;
    } catch (_) {
      return null;
    }
  }

  function syncOverlayVisuals() {
    try {
      const els = ensureOverlay();
      if (!els) return;
      const t = overlayState.theme || {};
      const cssKey = [
        overlayState.beam_enabled, overlayState.beam_style, overlayState.beam_color_variant,
        overlayState.beam_strength, overlayState.floating_menu_position, overlayState.active,
        overlayState.paused, t.bg, t.surface, t.border, t.text, t.muted, t.accent,
      ].join('|');
      if (cssKey !== lastOverlayCssKey) {
        els.styleEl.textContent = buildOverlayCss();
        lastOverlayCssKey = cssKey;
      }
      renderCursorInto(els.cursorSvg, overlayState.cursor_style, overlayState.cursorMode, overlayState.cursor_size_px);
      const showMenu = Boolean(overlayState.floating_menu_enabled && overlayState.active && !overlayState.menuHidden);
      els.menu.className = 'zb-menu' + (showMenu ? '' : ' hidden');
      els.dot.className = 'zb-dot' + (overlayState.paused ? ' paused' : '');
      els.status.textContent = overlayState.paused ? 'Human Control' : (overlayState.lastStatus || 'Zenko Active');
      els.pauseBtn.className = 'zb-btn' + (overlayState.paused ? ' active' : '');
      els.pauseBtn.textContent = overlayState.paused ? 'Resume' : 'Pause';
      els.marksBtn.className = 'zb-btn' + (overlayState.marksOn ? ' active' : '');
      if (overlayState.cursor_enabled && overlayState.active && !overlayState.paused) {
        els.cursorWrap.classList.add('visible');
      } else {
        els.cursorWrap.classList.remove('visible');
      }
      if (overlayHost) {
        overlayHost.style.display = overlayHiddenForCapture ? 'none' : '';
      }
      syncBeamAnimator();
    } catch (_) {}
  }

  function configureOverlay(cfg = {}) {
    try {
      if (cfg && typeof cfg === 'object') {
        const keys = [
          'beam_enabled', 'beam_style', 'beam_color_variant', 'beam_strength',
          'cursor_enabled', 'cursor_style', 'cursor_size_px',
          'floating_menu_enabled', 'floating_menu_position', 'page_agent_hud',
        ];
        for (const k of keys) {
          if (cfg[k] !== undefined) overlayState[k] = cfg[k];
        }
        if (cfg.theme && typeof cfg.theme === 'object') {
          overlayState.theme = { ...overlayState.theme, ...cfg.theme };
        }
        if (typeof cfg.paused === 'boolean') {
          overlayState.paused = cfg.paused;
          window.__zbrowser_takeover = cfg.paused;
        }
        if (typeof cfg.active === 'boolean') overlayState.active = cfg.active;
      }
      if (overlayState.active) syncOverlayVisuals();
    } catch (_) {}
    return { ok: true, overlay: overlayState };
  }

  async function glideCursorTo(x, y, opts = {}) {
    try {
      const gui = opts.gui !== false && overlayState.active;
      if (!gui || !overlayState.cursor_enabled || overlayState.paused) return;
      const els = ensureOverlay();
      if (!els) return;
      const nx = Math.max(2, Math.min((window.innerWidth || 1280) - 4, Math.round(x)));
      const ny = Math.max(2, Math.min((window.innerHeight || 840) - 4, Math.round(y)));
      const mode = opts.mode || 'default';
      if (mode !== overlayState.cursorMode) {
        overlayState.cursorMode = mode;
        renderCursorInto(els.cursorSvg, overlayState.cursor_style, mode, overlayState.cursor_size_px);
      }
      overlayState.cursorX = nx;
      overlayState.cursorY = ny;
      els.cursorWrap.classList.add('visible');
      els.cursorWrap.style.transform = 'translate3d(' + nx + 'px,' + ny + 'px,0)';
      if (opts.label && overlayState.page_agent_hud) {
        els.cursorTag.textContent = cleanText(opts.label, 34);
        els.cursorTag.classList.add('show');
        if (cursorBadgeTimer) clearTimeout(cursorBadgeTimer);
        cursorBadgeTimer = setTimeout(() => {
          if (els.cursorTag) els.cursorTag.classList.remove('show');
        }, 1500);
      }
      await settle(opts.fast ? 95 : 195);
      if (opts.ripple) {
        els.cursorWrap.classList.add('clicking');
        setTimeout(() => els.cursorWrap.classList.remove('clicking'), 150);
        const rip = document.createElement('div');
        rip.className = 'zb-ripple';
        rip.style.left = nx + 'px';
        rip.style.top = ny + 'px';
        els.root.appendChild(rip);
        setTimeout(() => rip.remove(), 480);
      }
    } catch (_) {}
  }

  function pulseHighlight(el, gui) {
    if (!gui || !el) return;
    try {
      const rect = el.getBoundingClientRect();
      const accent = (overlayState.theme && overlayState.theme.accent) || '#ea5829';
      const ring = document.createElement('div');
      ring.id = '__zbrowser_pulse';
      ring.style.cssText = 'position:fixed;pointer-events:none;z-index:2147483645;'
        + 'border:2px solid ' + accent + ';border-radius:6px;box-shadow:0 0 0 4px rgba(234,88,41,0.22);'
        + 'transition:opacity 320ms ease;left:' + Math.max(0, rect.left - 3) + 'px;'
        + 'top:' + Math.max(0, rect.top - 3) + 'px;width:' + (rect.width + 6) + 'px;'
        + 'height:' + (rect.height + 6) + 'px;';
      document.documentElement.appendChild(ring);
      setTimeout(() => { ring.style.opacity = '0'; }, 280);
      setTimeout(() => { ring.remove(); }, 620);
    } catch (_) {}
  }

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

  function hideOverlayForCapture() {
    overlayHiddenForCapture = true;
    stopBeamAnimator();
    if (overlayHost) overlayHost.style.display = 'none';
    const oldBanner = document.getElementById('__zbrowser_banner');
    if (oldBanner) oldBanner.remove();
    return { ok: true };
  }

  function restoreOverlayAfterCapture() {
    overlayHiddenForCapture = false;
    if (overlayHost && overlayState.active) overlayHost.style.display = '';
    syncBeamAnimator();
    return { ok: true };
  }

  function hideBanner() {
    if (bannerTimer) {
      clearTimeout(bannerTimer);
      bannerTimer = null;
    }
    return hideOverlayForCapture();
  }

  function showBanner(gui, statusText) {
    if (!gui) {
      overlayState.active = false;
      if (overlayHost) overlayHost.style.display = 'none';
      return { ok: true };
    }
    overlayState.active = true;
    overlayHiddenForCapture = false;
    overlayState.lastStatus = statusText ? ('Zenko · ' + cleanText(statusText, 30)) : 'Zenko Active';
    syncOverlayVisuals();
    return { ok: true };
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
    const healedRef = lastResolveHealed;
    if (!el) return { ok: false, error: 'Element not found for click target' };
    const beforeUrl = location.href;
    const label = elementLabel(el);
    ensureInViewport(el);
    const rect = el.getBoundingClientRect();
    const cx = Math.round(rect.left + rect.width / 2);
    const cy = Math.round(rect.top + rect.height / 2);
    showBanner(opts.gui, 'Click ' + cleanText(label, 26));
    await glideCursorTo(cx, cy, { gui: opts.gui, mode: 'pointer', label: 'Click ' + cleanText(label, 22), ripple: true });
    pulseHighlight(el, opts.gui);
    try { el.focus({ preventScroll: true }); } catch (_) {}
    const evInit = { bubbles: true, cancelable: true, clientX: cx, clientY: cy, view: window };
    el.dispatchEvent(new PointerEvent('pointerdown', evInit));
    el.dispatchEvent(new MouseEvent('mousedown', evInit));
    el.dispatchEvent(new PointerEvent('pointerup', evInit));
    el.dispatchEvent(new MouseEvent('mouseup', evInit));
    el.click();
    await settle(320);
    const diff = snapshotTree({ diff: true, maxChars: 3200 });
    const result = {
      ok: true,
      clicked: cleanText(label, 90),
      url_changed: location.href !== beforeUrl,
      url: location.href,
      title: document.title || '',
      ui_diff: diff.text,
    };
    if (healedRef) result.healed_ref = true;
    return result;
  }

  async function hoverAction(opts = {}) {
    const el = resolveElement(opts);
    if (!el) return { ok: false, error: 'Element not found for hover target' };
    const label = elementLabel(el);
    ensureInViewport(el);
    const rect = el.getBoundingClientRect();
    const cx = Math.round(rect.left + rect.width / 2);
    const cy = Math.round(rect.top + rect.height / 2);
    showBanner(opts.gui, 'Hover ' + cleanText(label, 26));
    await glideCursorTo(cx, cy, { gui: opts.gui, mode: 'pointer', label: 'Hover ' + cleanText(label, 22) });
    pulseHighlight(el, opts.gui);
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
      x: cx,
      y: cy,
      url: location.href,
      title: document.title || '',
      ui_diff: diff.text,
    };
  }

  async function moveCursorAction(opts = {}) {
    let cx = Number(opts.x);
    let cy = Number(opts.y);
    let label = '';
    let el = null;
    if (!Number.isFinite(cx) || !Number.isFinite(cy)) {
      el = resolveElement(opts);
      if (!el) return { ok: false, error: 'move_cursor requires (x, y) or valid ref/selector/text' };
      ensureInViewport(el);
      const r = el.getBoundingClientRect();
      cx = Math.round(r.left + r.width / 2);
      cy = Math.round(r.top + r.height / 2);
      label = elementLabel(el);
    } else {
      el = currentDoc().elementFromPoint(cx, cy);
      if (el) label = elementLabel(el);
    }
    showBanner(opts.gui, label ? ('Move -> ' + cleanText(label, 22)) : ('Move (' + cx + ',' + cy + ')'));
    await glideCursorTo(cx, cy, {
      gui: opts.gui,
      mode: el && isInteractive(el) ? 'pointer' : 'default',
      label: label ? cleanText(label, 22) : ('(' + cx + ',' + cy + ')'),
    });
    if (el) {
      const evInit = { bubbles: true, cancelable: true, clientX: cx, clientY: cy, view: window };
      el.dispatchEvent(new PointerEvent('pointermove', evInit));
      el.dispatchEvent(new MouseEvent('mousemove', evInit));
      el.dispatchEvent(new MouseEvent('mouseover', evInit));
    }
    return {
      ok: true,
      x: cx,
      y: cy,
      target: cleanText(label, 80),
      ref: el ? getStableRef(el) : '',
      url: location.href,
    };
  }

  async function clickAtAction(opts = {}) {
    const cx = Number(opts.x) || 0;
    const cy = Number(opts.y) || 0;
    const count = Math.max(1, Math.min(2, Number(opts.clickCount) || 1));
    showBanner(opts.gui, 'Click (' + Math.round(cx) + ',' + Math.round(cy) + ')');
    await glideCursorTo(cx, cy, { gui: opts.gui, mode: 'pointer', label: 'Click', ripple: true });
    const el = currentDoc().elementFromPoint(cx, cy);
    if (!el) return { ok: false, error: 'No element at (' + cx + ',' + cy + ')' };
    try { el.focus({ preventScroll: true }); } catch (_) {}
    const evInit = { bubbles: true, cancelable: true, clientX: cx, clientY: cy, view: window, detail: count };
    for (let i = 0; i < count; i += 1) {
      el.dispatchEvent(new PointerEvent('pointerdown', evInit));
      el.dispatchEvent(new MouseEvent('mousedown', evInit));
      el.dispatchEvent(new PointerEvent('pointerup', evInit));
      el.dispatchEvent(new MouseEvent('mouseup', evInit));
      el.click();
    }
    if (count >= 2) el.dispatchEvent(new MouseEvent('dblclick', evInit));
    return { ok: true, x: cx, y: cy, target: cleanText(elementLabel(el), 80) };
  }

  function focusElementAction(opts = {}) {
    const el = resolveElement(opts);
    const healedRef = lastResolveHealed;
    if (!el) return { ok: false, error: 'Element not found for focus target' };
    ensureInViewport(el);
    try { el.focus({ preventScroll: true }); } catch (_) {}
    const r = el.getBoundingClientRect();
    const out = {
      ok: true,
      ref: getStableRef(el),
      label: cleanText(elementLabel(el), 80),
      x: Math.round(r.left + r.width / 2),
      y: Math.round(r.top + r.height / 2),
    };
    if (healedRef) out.healed_ref = true;
    return out;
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

  function setFileInputFiles(selector, specs) {
    const doc = currentDoc();
    let input = selector ? doc.querySelector(selector) : null;
    if (!input) input = doc.querySelector('[data-zbrowser-upload="1"]') || doc.querySelector('input[type="file"]');
    if (!input) return { ok: false, error: 'File input element not found' };
    if (typeof DataTransfer === 'undefined' || typeof File === 'undefined') {
      return { ok: false, error: 'DataTransfer/File API unavailable in this browser context' };
    }
    const items = Array.isArray(specs) ? specs : [];
    const dt = new DataTransfer();
    for (let i = 0; i < items.length; i += 1) {
      const spec = items[i] || {};
      const bin = atob(String(spec.data_base64 || spec.base64 || ''));
      const bytes = new Uint8Array(bin.length);
      for (let j = 0; j < bin.length; j += 1) {
        bytes[j] = bin.charCodeAt(j);
      }
      const file = new File([bytes], String(spec.name || 'upload.bin'), {
        type: String(spec.mime || 'application/octet-stream'),
      });
      dt.items.add(file);
    }
    input.files = dt.files;
    input.dispatchEvent(new Event('input', { bubbles: true }));
    input.dispatchEvent(new Event('change', { bubbles: true }));
    return { ok: true, count: dt.files.length };
  }

  async function typeAction(opts = {}) {
    const el = resolveElement(opts);
    const healedRef = lastResolveHealed;
    if (!el) return { ok: false, error: 'Element not found for type target' };
    const beforeUrl = location.href;
    ensureInViewport(el);
    const rect = el.getBoundingClientRect();
    const cx = Math.round(rect.left + rect.width / 2);
    const cy = Math.round(rect.top + rect.height / 2);
    const label = elementLabel(el);
    showBanner(opts.gui, 'Type ' + cleanText(label, 22));
    await glideCursorTo(cx, cy, { gui: opts.gui, mode: 'text', label: 'Type ' + cleanText(label, 20), ripple: true });
    pulseHighlight(el, opts.gui);
    try { el.focus({ preventScroll: true }); } catch (_) {}
    const nextVal = opts.clear === false ? (String(el.value || '') + String(opts.text || '')) : String(opts.text || '');
    setNativeValue(el, nextVal);
    if (opts.submit) {
      el.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', code: 'Enter', keyCode: 13, which: 13, bubbles: true, cancelable: true }));
      el.dispatchEvent(new KeyboardEvent('keypress', { key: 'Enter', code: 'Enter', keyCode: 13, which: 13, bubbles: true, cancelable: true }));
      const form = el.form || (el.closest && el.closest('form'));
      if (form) {
        const submitBtn = form.querySelector('button[type="submit"], input[type="submit"], button[aria-label*="Search" i]');
        if (typeof form.requestSubmit === 'function') {
          try { form.requestSubmit(submitBtn || undefined); } catch (_) { if (submitBtn) try { submitBtn.click(); } catch (_) {} }
        } else if (submitBtn) {
          try { submitBtn.click(); } catch (_) {}
        } else {
          try { form.submit(); } catch (_) {}
        }
      }
      el.dispatchEvent(new KeyboardEvent('keyup', { key: 'Enter', code: 'Enter', keyCode: 13, which: 13, bubbles: true, cancelable: true }));
    }
    await settle(opts.submit ? 380 : 180);
    const diff = snapshotTree({ diff: true, maxChars: 3000 });
    const out = {
      ok: true,
      target: cleanText(label, 80),
      masked: isSensitiveInput(el),
      url_changed: location.href !== beforeUrl,
      url: location.href,
      ui_diff: diff.text,
    };
    if (healedRef) out.healed_ref = true;
    return out;
  }

  async function fillFormAction(opts = {}) {
    const fields = Array.isArray(opts.fields) ? opts.fields : [];
    const filled = [];
    const missing = [];
    let lastForm = null;
    let lastFocused = null;
    showBanner(opts.gui, 'Fill Form (' + fields.length + ')');
    for (const f of fields) {
      const el = resolveElement(f);
      if (!el) {
        missing.push(f.ref || f.label || f.selector || String(f.index));
        continue;
      }
      ensureInViewport(el);
      const r = el.getBoundingClientRect();
      await glideCursorTo(r.left + r.width / 2, r.top + r.height / 2, {
        gui: opts.gui,
        mode: 'text',
        label: 'Fill ' + cleanText(elementLabel(el), 18),
        fast: true,
        ripple: true,
      });
      pulseHighlight(el, opts.gui);
      try { el.focus({ preventScroll: true }); } catch (_) {}
      lastFocused = el;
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
      else if (el.closest && el.closest('form')) lastForm = el.closest('form');
      filled.push(cleanText(elementLabel(el), 60));
    }
    if (opts.submit && lastForm) {
      try {
        const submitBtn = lastForm.querySelector('button[type="submit"], input[type="submit"], button[aria-label*="Search" i]');
        if (typeof lastForm.requestSubmit === 'function') lastForm.requestSubmit(submitBtn || undefined);
        else if (submitBtn) submitBtn.click();
        else lastForm.submit();
      } catch (_) {}
    } else if (lastFocused) {
      try { lastFocused.focus({ preventScroll: true }); } catch (_) {}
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

  // ─── Chrome-Parity AXTree, Frames, Routes, Emulation & Page-Agent Integration ───
  function axSnapshotAction() {
    axIdToNode.clear();
    nextAxSeq = 1;
    const found = [];
    const doc = currentDoc();
    walkDom(doc.body || doc.documentElement, found, false, 320);
    const rootId = 'root';
    const childIds = [];
    const nodes = [];
    for (let i = 0; i < found.length; i += 1) {
      const item = found[i];
      const bid = nextAxSeq++;
      axIdToNode.set(bid, item.el);
      const nid = 'wk_' + bid;
      childIds.push(nid);
      const props = [];
      if (item.el.disabled || item.el.getAttribute('aria-disabled') === 'true') {
        props.push({ name: 'disabled', value: { value: true } });
      }
      if (item.el.checked) props.push({ name: 'checked', value: { value: true } });
      if (item.el.getAttribute('aria-expanded') === 'true') {
        props.push({ name: 'expanded', value: { value: true } });
      }
      const val = (item.el.tagName === 'INPUT' || item.el.tagName === 'TEXTAREA')
        ? (isSensitiveInput(item.el) ? '[MASKED]' : cleanText(item.el.value || '', 80))
        : '';
      nodes.push({
        nodeId: nid,
        parentId: rootId,
        ignored: false,
        backendDOMNodeId: bid,
        role: { value: item.role },
        name: { value: item.label || '' },
        value: val ? { value: val } : undefined,
        properties: props,
        childIds: [],
      });
    }
    nodes.unshift({
      nodeId: rootId,
      ignored: false,
      role: { value: 'RootWebArea' },
      name: { value: cleanText(document.title || '', 120) },
      childIds,
    });
    return nodes;
  }

  function resolveAxNodeAction(backendId) {
    const el = axIdToNode.get(Number(backendId));
    if (!el || !el.isConnected) {
      return { ok: false, error: 'AXTree element no longer attached; refresh `tree(axtree=true)`' };
    }
    ensureInViewport(el);
    const r = el.getBoundingClientRect();
    return {
      ok: true,
      x: Math.round((r.left + r.width / 2) * 10) / 10,
      y: Math.round((r.top + r.height / 2) * 10) / 10,
      ref: getStableRef(el),
      label: cleanText(elementLabel(el), 80),
    };
  }

  function listFramesAction() {
    const frames = [{
      index: 0,
      frame_id: 'main',
      parent_id: null,
      name: '',
      url: location.href,
      is_main: true,
      active: activeFrameId === 'main',
    }];
    const iframes = Array.from(document.querySelectorAll('iframe')).slice(0, 24);
    for (let i = 0; i < iframes.length; i += 1) {
      const f = iframes[i];
      let fUrl = f.getAttribute('src') || '';
      try {
        if (f.contentWindow && f.contentWindow.location && f.contentWindow.location.href) {
          fUrl = f.contentWindow.location.href;
        }
      } catch (_) {}
      const fid = 'frame_' + (i + 1);
      frames.push({
        index: i + 1,
        frame_id: fid,
        parent_id: 'main',
        name: f.getAttribute('name') || f.id || '',
        url: fUrl,
        is_main: false,
        active: activeFrameId === fid,
      });
    }
    return frames;
  }

  function selectFrameAction(target) {
    const t = String(target || 'main').trim();
    if (!t || t.toLowerCase() === 'main' || t === '0') {
      activeFrameDoc = null;
      activeFrameId = 'main';
      return { ok: true, frame: listFramesAction()[0] };
    }
    const iframes = Array.from(document.querySelectorAll('iframe')).slice(0, 24);
    let idx = -1;
    const parsed = Number.parseInt(t, 10);
    if (Number.isFinite(parsed) && parsed >= 1 && parsed <= iframes.length) {
      idx = parsed - 1;
    } else {
      const low = t.toLowerCase();
      idx = iframes.findIndex((f, i) =>
        ('frame_' + (i + 1)) === low
        || (f.getAttribute('name') || '').toLowerCase().includes(low)
        || (f.getAttribute('src') || '').toLowerCase().includes(low)
        || (f.id || '').toLowerCase() === low
      );
    }
    if (idx < 0) return { ok: false, error: 'Iframe `' + t + '` not found' };
    try {
      const doc = iframes[idx].contentDocument;
      if (!doc || !doc.documentElement) {
        return { ok: false, error: 'Iframe `' + t + '` is cross-origin or inaccessible from WebKit DOM' };
      }
      activeFrameDoc = doc;
      activeFrameId = 'frame_' + (idx + 1);
      const all = listFramesAction();
      return { ok: true, frame: all[idx + 1] };
    } catch (e) {
      return { ok: false, error: 'Cross-origin iframe access blocked: ' + String(e) };
    }
  }

  function setRoutesAction(rules) {
    activeRoutes = Array.isArray(rules) ? rules : [];
    return { ok: true, count: activeRoutes.length };
  }

  function applyEmulationAction(spec = {}) {
    try {
      if (spec.color_scheme === 'dark' || spec.color_scheme === 'light') {
        document.documentElement.style.colorScheme = spec.color_scheme;
      }
      if (typeof spec.latitude === 'number' && typeof spec.longitude === 'number' && navigator.geolocation) {
        const coords = {
          latitude: spec.latitude,
          longitude: spec.longitude,
          accuracy: Number(spec.accuracy) || 25,
          altitude: null,
          altitudeAccuracy: null,
          heading: null,
          speed: null,
        };
        const fakePos = { coords, timestamp: Date.now() };
        navigator.geolocation.getCurrentPosition = (cb) => { if (typeof cb === 'function') cb(fakePos); };
      }
    } catch (_) {}
    return { ok: true };
  }

  function pageAgentHighlight(enable) {
    const id = '__zbrowser_pa_boxes';
    const existing = document.getElementById(id);
    if (existing) existing.remove();
    overlayState.marksOn = Boolean(enable);
    if (!enable) return { ok: true, count: 0 };
    const found = [];
    const doc = currentDoc();
    walkDom(doc.body || doc.documentElement, found, true, 120);
    lastNodes = found.map((f) => f.el);
    lastNodeMeta = found.map((f) => ({ interactive: f.interactive, role: f.role }));
    const accent = (overlayState.theme && overlayState.theme.accent) || '#ea5829';
    const bg = (overlayState.theme && overlayState.theme.bg) || '#0a0a0b';
    const layer = document.createElement('div');
    layer.id = id;
    layer.style.cssText = 'position:fixed;inset:0;pointer-events:none;z-index:2147483644;';
    let count = 0;
    for (let i = 0; i < found.length && count < 90; i += 1) {
      if (!found[i].interactive) continue;
      const el = found[i].el;
      const r = el.getBoundingClientRect();
      if (r.width < 6 || r.height < 6) continue;
      const refId = getStableRef(el);
      const box = document.createElement('div');
      box.style.cssText = 'position:fixed;left:' + Math.round(r.left) + 'px;top:' + Math.round(r.top)
        + 'px;width:' + Math.round(r.width) + 'px;height:' + Math.round(r.height) + 'px;'
        + 'border:1.5px solid ' + accent + ';border-radius:4px;background:rgba(234,88,41,0.06);';
      const tag = document.createElement('span');
      tag.textContent = '@' + refId;
      tag.style.cssText = 'position:absolute;left:-1px;top:-15px;background:' + accent + ';color:' + bg
        + ';font:700 9.5px/1.2 ui-monospace,monospace;padding:1px 4px;border-radius:3px;white-space:nowrap;';
      box.appendChild(tag);
      layer.appendChild(box);
      count += 1;
    }
    document.documentElement.appendChild(layer);
    return { ok: true, count };
  }

  function pageAgentObserve(opts = {}) {
    const maxItems = Math.max(10, Math.min(120, Number(opts.maxItems) || 55));
    const doc = currentDoc();
    const vw = window.innerWidth || 1280;
    const vh = window.innerHeight || 840;
    const scrollY = Math.round(window.scrollY || 0);
    const scrollH = Math.round((doc.documentElement && doc.documentElement.scrollHeight) || vh);
    const scrollPct = scrollH > vh ? Math.min(100, Math.round((scrollY / (scrollH - vh)) * 100)) : 100;

    const found = [];
    walkDom(doc.body || doc.documentElement, found, Boolean(opts.viewportOnly), 220);
    lastNodes = found.map((f) => f.el);
    lastNodeMeta = found.map((f) => ({ interactive: f.interactive, role: f.role }));

    const elements = [];
    let skipRef = null;
    let skipLabel = '';
    for (let i = 0; i < found.length; i += 1) {
      const f = found[i];
      const refId = getStableRef(f.el);
      const lowLbl = (f.label || '').toLowerCase();
      if (!skipRef && f.interactive && (lowLbl === 'skip' || lowLbl.includes('skip ad') || lowLbl.includes('skip ads'))) {
        skipRef = '@' + refId;
        skipLabel = f.label;
      }
      if (elements.length < maxItems && (f.interactive || f.label)) {
        const r = f.el.getBoundingClientRect();
        const tag = f.el.tagName.toUpperCase();
        let val = '';
        if (tag === 'INPUT' || tag === 'TEXTAREA') {
          val = isSensitiveInput(f.el) ? '[MASKED]' : cleanText(f.el.value || '', 40);
        }
        elements.push({
          index: i,
          ref: '@' + refId,
          role: f.role,
          label: cleanText(f.label, 80),
          value: val,
          bounds: [Math.round(r.left), Math.round(r.top), Math.round(r.width), Math.round(r.height)],
        });
      }
    }

    // Active media / video + ad detector (crucial for YouTube/streaming apps)
    const media = [];
    const adShowing = doc.querySelectorAll('.ad-showing, .ytp-ad-player-overlay, [class*="ad-interrupting"]').length > 0;
    for (const v of Array.from(doc.querySelectorAll('video, audio')).slice(0, 4)) {
      const r = v.getBoundingClientRect();
      media.push({
        tag: v.tagName.toLowerCase(),
        paused: Boolean(v.paused),
        muted: Boolean(v.muted),
        volume: Number.isFinite(v.volume) ? Math.round(v.volume * 100) / 100 : 1,
        currentTime: Number.isFinite(v.currentTime) ? Math.round(v.currentTime * 10) / 10 : 0,
        duration: Number.isFinite(v.duration) ? Math.round(v.duration * 10) / 10 : null,
        readyState: v.readyState || 0,
        visible: r.width >= 10 && r.height >= 10,
      });
    }

    const activeEl = doc.activeElement;
    const activeSummary = activeEl && activeEl !== doc.body
      ? {
          tag: activeEl.tagName.toLowerCase(),
          ref: '@' + getStableRef(activeEl),
          role: elementRole(activeEl),
          label: cleanText(elementLabel(activeEl), 60),
          value: (activeEl.tagName === 'INPUT' || activeEl.tagName === 'TEXTAREA')
            ? (isSensitiveInput(activeEl) ? '[MASKED]' : cleanText(activeEl.value || '', 50))
            : '',
        }
      : null;

    const lines = [
      'PageAgent Observe: ' + cleanText(document.title || '(untitled)', 90) + ' | ' + location.href,
      'Viewport: ' + vw + 'x' + vh + ' | Scroll: ' + scrollPct + '% (' + scrollY + '/' + scrollH + 'px) | Inflight: ' + inflight,
    ];
    if (activeSummary) {
      lines.push('Focused: ' + activeSummary.ref + ' ' + activeSummary.role + ' "' + activeSummary.label + '"' + (activeSummary.value ? ' val="' + activeSummary.value + '"' : ''));
    }
    if (media.length > 0) {
      const m = media[0];
      lines.push(
        'Media[' + m.tag + ']: ' + (m.paused ? 'PAUSED' : 'PLAYING')
        + ' muted=' + m.muted + ' vol=' + m.volume + ' t=' + m.currentTime + '/' + (m.duration ?? '?') + 's'
        + (adShowing ? ' [AD_SHOWING]' : '')
        + (skipRef ? ' [SKIP_AVAILABLE: ' + skipRef + ' "' + skipLabel + '"]' : '')
      );
    }
    lines.push('Interactive Targets (' + elements.length + '/' + found.length + '):');
    for (const item of elements) {
      lines.push(
        '[' + item.index + '] ' + item.ref + ' ' + item.role
        + (item.label ? ' "' + item.label + '"' : '')
        + (item.value ? ' val="' + item.value + '"' : '')
        + ' @(' + item.bounds[0] + ',' + item.bounds[1] + ' ' + item.bounds[2] + 'x' + item.bounds[3] + ')'
      );
    }

    return {
      ok: true,
      url: location.href,
      title: document.title || '',
      viewport: { width: vw, height: vh },
      scroll: { y: scrollY, height: scrollH, pct: scrollPct },
      active_element: activeSummary,
      ad_showing: adShowing,
      skip_ref: skipRef,
      media,
      elements,
      human_takeover: Boolean(overlayState.paused),
      summary: lines.join('\n'),
    };
  }

  async function pageAgentAct(opts = {}) {
    const steps = Array.isArray(opts.steps) ? opts.steps.slice(0, 10) : [];
    const results = [];
    const gui = Boolean(opts.gui);
    showBanner(gui, 'PageAgent (' + steps.length + ' steps)');
    for (let i = 0; i < steps.length; i += 1) {
      const step = steps[i] || {};
      const act = String(step.action || step.op || '').trim().toLowerCase();
      let res = { ok: false, error: 'unknown page_agent step: ' + act };
      if (act === 'click') res = await clickAction({ ...step, gui });
      else if (act === 'type') res = await typeAction({ ...step, gui });
      else if (act === 'hover') res = await hoverAction({ ...step, gui });
      else if (act === 'move_cursor' || act === 'move') res = await moveCursorAction({ ...step, gui });
      else if (act === 'scroll') res = await scrollAction({ ...step, gui });
      else if (act === 'select') res = await selectAction({ ...step, gui });
      else if (act === 'wait' || act === 'wait_ms') {
        const ms = Math.max(50, Math.min(8000, Number(step.wait_ms || step.ms) || 500));
        await settle(ms);
        res = { ok: true, waited_ms: ms };
      } else if (act === 'press_key' || act === 'key') {
        if (step.ref || step.selector || step.text || step.index !== undefined) {
          focusElementAction(step);
        }
        const key = String(step.key || 'Enter');
        const el = currentDoc().activeElement || document.body;
        const kc = key === 'Enter' ? 13 : key === 'Escape' ? 27 : key === 'Tab' ? 9 : 0;
        const kOpts = { key, code: key, keyCode: kc, which: kc, bubbles: true, cancelable: true };
        el.dispatchEvent(new KeyboardEvent('keydown', kOpts));
        el.dispatchEvent(new KeyboardEvent('keypress', kOpts));
        if (kc === 13) {
          const form = el && (el.form || (el.closest && el.closest('form')));
          if (form) {
            const btn = form.querySelector('button[type="submit"], input[type="submit"], button[aria-label*="Search" i]');
            if (typeof form.requestSubmit === 'function') {
              try { form.requestSubmit(btn || undefined); } catch (_) { if (btn) try { btn.click(); } catch (_) {} }
            } else if (btn) try { btn.click(); } catch (_) {}
          }
        }
        el.dispatchEvent(new KeyboardEvent('keyup', kOpts));
        await settle(260);
        res = { ok: true, key };
      }
      results.push({ step: i + 1, action: act, ok: Boolean(res.ok), error: res.error || null });
      if (!res.ok && opts.stop_on_error !== false) break;
    }
    const obs = pageAgentObserve({ viewportOnly: false, maxItems: 35 });
    return {
      ok: results.every((r) => r.ok),
      steps_completed: results.length,
      results,
      url: location.href,
      title: document.title || '',
      summary: obs.summary,
    };
  }

  window.__zbrowser = {
    __v: 11,
    tree: snapshotTree,
    extract: extractMarkdown,
    extractStructured,
    pageHtml: pageHtmlAction,
    inspect: inspectAction,
    auditLayout: auditLayoutAction,
    click: clickAction,
    clickAt: clickAtAction,
    hover: hoverAction,
    moveCursor: moveCursorAction,
    focusElement: focusElementAction,
    tagUploadTarget,
    setFileInputFiles,
    configureDialog,
    dialogLog: () => dialogRing.slice(),
    trimMediaAndCaches,
    type: typeAction,
    fillForm: fillFormAction,
    select: selectAction,
    scroll: scrollAction,
    waitFor: waitForAction,
    mark: setMarks,
    network: getNetwork,
    console: getConsole,
    axSnapshot: axSnapshotAction,
    resolveAxNode: resolveAxNodeAction,
    listFrames: listFramesAction,
    selectFrame: selectFrameAction,
    setRoutes: setRoutesAction,
    applyEmulation: applyEmulationAction,
    pageAgentObserve,
    pageAgentHighlight,
    pageAgentAct,
    configureOverlay,
    glideCursorTo,
    hideOverlayForCapture,
    restoreOverlayAfterCapture,
    showBanner,
    hideBanner,
    info: () => ({
      url: location.href,
      title: document.title || '',
      readyState: document.readyState,
      inflight,
      human_takeover: Boolean(overlayState.paused),
    }),
  };

  if (window.__zbrowser_pending_overlay && typeof window.__zbrowser_pending_overlay === 'object') {
    try {
      configureOverlay(window.__zbrowser_pending_overlay);
    } catch (_) {}
  }
})();
