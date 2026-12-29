'use strict';
// TeX Editor: the browser only renders and reads the model; Rust generates the .tex.

const $ = (s, r = document) => r.querySelector(s);
const TOKEN = $('meta[name=token]').content;
const LISTS = ['itemize', 'enumerate', 'description', 'compactitem', 'compactenum'];
const KMACROS = {
  '\\celsius': '{^\\circ\\mathrm{C}}', '\\percent': '\\%', '\\degree': '^\\circ',
  '\\SI': '#1\\,\\mathrm{#2}', '\\qty': '#1\\,\\mathrm{#2}', '\\si': '\\mathrm{#1}',
  '\\num': '#1', '\\unit': '\\mathrm{#1}', '\\kilo': 'k', '\\gram': 'g', '\\metre': 'm',
  '\\meter': 'm', '\\second': 's', '\\litre': 'L', '\\liter': 'L', '\\mole': 'mol',
  '\\milli': 'm', '\\micro': '\\mu ', '\\per': '/', '\\joule': 'J', '\\kelvin': 'K',
};

const S = {
  path: null, blocks: [], styles: {}, files: [], dirtyFiles: new Set(),
  dirtyId: null, timer: null, ver: 0, busy: false, buffer: '', lastId: null,
  showSource: false, srcEditing: false,
};
let chain = Promise.resolve();

// ------------------------------------------------------------------ util
async function api(name, body = {}) {
  const r = await fetch('/api/' + name, {
    method: 'POST',
    headers: { 'x-token': TOKEN, 'content-type': 'application/json' },
    body: JSON.stringify(body),
  });
  const j = await r.json().catch(() => ({ error: r.statusText }));
  if (!r.ok || j.error) { const e = new Error(j.error || r.statusText); e.status = r.status; throw e; }
  return j;
}
function enqueue(fn) {
  chain = chain.then(fn).catch(err => toast(err.message, true));
  return chain;
}
let toastT;
function toast(msg, err) {
  const t = $('#toast');
  t.textContent = msg; t.className = err ? 'err' : ''; t.hidden = false;
  clearTimeout(toastT); toastT = setTimeout(() => (t.hidden = true), err ? 6000 : 2200);
}
function el(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
}
function esc(s) { return s.replace(/[&<>]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;' }[c])); }
function pretty(name) { return name.replace(/\*$/, '').replace(/^./, c => c.toUpperCase()); }

function braceArgs(src) {
  const out = []; let d = 0, start = -1;
  for (let i = 0; i < src.length; i++) {
    const c = src[i];
    if (c === '\\') { i++; continue; }
    if (c === '{') { if (d === 0) start = i + 1; d++; }
    else if (c === '}') { d--; if (d === 0) out.push(src.slice(start, i)); }
  }
  return out;
}

// siunitx inside a formula, which KaTeX doesn't know: \SI{10}{\metre} -> \text{10 m}
function siInMath(tex) {
  const re = /\\(SIrange|numrange|SI|si|qty|unit|num|ang)(?![a-zA-Z])\s*(?:\[[^\]]*\])?/g;
  let out = '', at = 0, m;
  while ((m = re.exec(tex))) {
    let k = re.lastIndex, src = '\\' + m[1];
    for (let n = { SIrange: 3, numrange: 2, SI: 2, qty: 2 }[m[1]] || 1; n && tex[k] === '{'; n--) {
      const e = tvClose(tex, k);
      if (e < 0) break;
      src += tex.slice(k, e + 1); k = e + 1;
    }
    out += tex.slice(at, m.index) + `\\text{${siText(src).replace(/%/g, '\\%')}}`;
    at = re.lastIndex = k;
  }
  return out + tex.slice(at);
}
let kmacros = null, kmacrosOf = null;
function mathMacros() {
  if (kmacrosOf !== S.styles) {
    kmacrosOf = S.styles;
    kmacros = { ...KMACROS };
    for (const [k, d] of Object.entries(tvDefs())) if (d.opt == null && !/\\(par|begin|if|SI|qty)\b/.test(d.body)) kmacros[k] = d.body;
  }
  return { ...kmacros };
}
function katexInto(node, tex, display) {
  const plain = () => { node.textContent = tex.replace(/\\[a-zA-Z]+|\\./g, ' ').replace(/[{}$]/g, '').trim(); };
  if (!window.katex) { plain(); return false; }
  try {
    katex.render(siInMath(tex), node, { displayMode: display, throwOnError: true, strict: 'ignore', macros: mathMacros() });
    return true;
  } catch (e) {
    plain(); node.classList.add('err'); node.title = 'This formula could not be drawn here. The PDF shows it as compiled.';
    return false;
  }
}
function stripMath(src) {
  if (src.startsWith('$$')) return src.slice(2, -2);
  if (src.startsWith('$')) return src.slice(1, -1);
  if (src.startsWith('\\(') || src.startsWith('\\[')) return src.slice(2, -2);
  return src;
}
const UNITS = {
  celsius: '°C', percent: '%', degree: '°', kilo: 'k', gram: 'g', metre: 'm', meter: 'm',
  second: 's', litre: 'L', liter: 'L', mole: 'mol', milli: 'm', micro: 'µ', per: '/',
  squared: '²', cubed: '³', joule: 'J', kelvin: 'K', hour: 'h', minute: 'min', calorie: 'cal',
  watt: 'W', volt: 'V', ampere: 'A', newton: 'N', pascal: 'Pa', hertz: 'Hz', mega: 'M', giga: 'G',
  centi: 'c', nano: 'n', ohm: 'Ω', tonne: 't', day: 'd', pico: 'p', femto: 'f', deci: 'd', hecto: 'h', deca: 'da', tera: 'T',
  coulomb: 'C', farad: 'F', tesla: 'T', weber: 'Wb', henry: 'H', siemens: 'S', kilogram: 'kg', candela: 'cd', lumen: 'lm', lux: 'lx',
  electronvolt: 'eV', bar: 'bar', becquerel: 'Bq', hectare: 'ha', dalton: 'Da', degreeCelsius: '°C', angstrom: 'Å', arcminute: '′', arcsecond: '″',
};
function unitText(u) {
  // \, \; \: \! are thin spaces: they don't show up as text in the PDF
  return u.replace(/\\[,;:! ]/g, ' ').replace(/\\([a-zA-Z]+)/g, (m, n) => UNITS[n] ?? n).replace(/[{}~]/g, '').replace(/[ \t\n]+/g, '');
}
const SUP = { '-': '⁻', 0: '⁰', 1: '¹', 2: '²', 3: '³', 4: '⁴', 5: '⁵', 6: '⁶', 7: '⁷', 8: '⁸', 9: '⁹' };
function siNum(n) { return n.replace(/\{,\}/g, ',').replace(/e([+-]?\d+)$/i, (m, x) => ' × 10' + [...x.replace('+', '')].map(c => SUP[c]).join('')).replace(/^ × /, ''); }
function siText(src) {
  const name = (src.match(/^\\([a-zA-Z]+)/) || [])[1];
  const a = braceArgs(src);
  if (name === 'si' || name === 'unit') return unitText(a[0] || '');
  if (name === 'num') return siNum(a[0] || '');
  if (name === 'ang') return (a[0] || '') + '°';
  if (name === 'SIrange' || name === 'numrange') return `${a[0]}–${a[1]} ${unitText(a[2] || '')}`;
  const u = unitText(a[1] || '');
  return siNum(a[0] || '') + (u === '%' || u === '°' ? ' ' : ' ') + u;
}

// ------------------------------------------------------------- rendering
// \small, \bfseries, \color{x}... change what comes after them, up to the end of
// the group: the rest goes in a styled span (which readInl looks through)
const DECL_RE = /^\\(tiny|scriptsize|footnotesize|small|normalsize|large|Large|LARGE|huge|Huge|bfseries|mdseries|itshape|upshape|scshape|normalfont|sffamily|ttfamily|rmfamily|color|fontsize|hfill)(?![a-zA-Z])/;
function renderInl(nodes, parent) {
  let cur = parent;
  for (const n of nodes || []) {
    cur.append(renderNode(n));
    if (n.t !== 'atom' || !DECL_RE.test(n.src)) continue;
    const sp = el('span', 'decl-run');
    if (/^\\hfill/.test(n.src)) sp.classList.add('tv-right'); else applyDecls(sp, n.src);
    cur.append(sp);
    cur = sp;
  }
}
function renderNode(n) {
  switch (n.t) {
    case 'text': return document.createTextNode(n.v);
    case 'fmt': {
      const tag = { textbf: 'b', textit: 'i', emph: 'i', textsl: 'i', underline: 'u', uline: 'u', textsuperscript: 'sup', textsubscript: 'sub', texttt: 'code' }[n.cmd] || 'span';
      const e = el(tag, { textsc: 'sc', textsf: 'sf' }[n.cmd] || '');
      e.dataset.cmd = n.cmd;
      renderInl(n.c, e);
      return e;
    }
    case 'group': {
      const e = el('span', 'grp');
      renderInl(n.c, e);
      return e;
    }
    case 'macro': return renderMacro(n);
    case 'atom': return renderAtom(n);
  }
  return document.createTextNode('');
}
// figure number ("1.1") from the macro's \label and the .aux of the last build
function figKey(n, M) {
  if (!M.label) return '';
  const vals = n.args.map(a => a.raw != null ? a.raw : '');
  if (M.labelopt && !(n.args[0] && n.args[0].opt)) vals.unshift(String(M.default));
  return M.label.replace(/#(\d)/g, (_, d) => (vals[+d - 1] || '').trim());
}
function figNumber(key) {
  const labels = typeof PG !== 'undefined' && PG.layout && PG.layout.labels;
  return (labels && labels[key]) || '?';
}

function renderMacro(n) {
  const e = el('span', 'macro');
  e.contentEditable = 'false';
  // each text argument keeps its field index (data-ai), which doesn't change
  // even if another argument comes before it (e.g. an image's optional width)
  e.dataset.meta = JSON.stringify({ name: n.name, args: n.args.map((a, k) => (a.c ? { text: true, ai: k } : { opt: a.opt, raw: a.raw })) });
  e.append(el('span', 'mname', n.name.slice(1)));
  const M = (S.macros || {})[n.name];
  const mand = n.args.filter(a => !a.opt);
  const fileArg = M && M.id != null ? mand[M.id] : n.args.find(a => !a.opt && a.raw != null);
  if (!M) return drawMacro(e, n);
  if (fileArg && fileArg.raw != null && (M || /imag|fig|graphic/i.test(n.name)) && /^[\w./-]+$/.test(fileArg.raw.trim())) {
    const img = el('img', 'mimg');
    // a macro pode montar o caminho (imagens/sub/#1.png): usa o mesmo caminho
    const imgName = M && M.path ? M.path.replace(/#\d/, fileArg.raw.trim()) : fileArg.raw.trim();
    img.src = `/api/img?doc=${encodeURIComponent(S.path)}&name=${encodeURIComponent(imgName)}`;
    img.onerror = () => {
      // no file: the PDF shows the placeholder with the description, so it reappears
      e.querySelectorAll('.marg.mhide').forEach(x => x.classList.remove('mhide'));
      img.replaceWith(el('div', 'mimg missing', '[image ' + fileArg.raw.trim() + ']'));
    };
    img.draggable = false;
    if (M) {
      const opt = n.args[0] && n.args[0].opt && M.opt ? parseFloat(n.args[0].raw) : NaN;
      const w = isNaN(opt) ? M.default : opt;
      e.dataset.img = '1';
      e.dataset.w = w;
      if (isNaN(opt) && M.hmax) {
        // no width of its own: the macro's rule, e.g. width=\linewidth,
        // height=\PASImageHeight,keepaspectratio (as large as fits in both)
        sizeImg(img, `width=${w}\\linewidth,height=${M.hmax},keepaspectratio`);
        // its real width is measured when needed (imgWidth)
        e.dataset.fit = '1';
      } else img.style.width = (w * 100).toFixed(1) + '%';
    }
    e.append(img);
  }
  if (M && M.centered) e.classList.add('mcenter');
  let mi = -1;
  n.args.forEach((a, k) => {
    if (!a.opt) mi++;
    if (a.c) {
      const s = el('span', 'marg');
      s.contentEditable = 'true';
      s.dataset.ai = k;
      if (M && M.hidden && M.hidden.includes(mi) && e.querySelector('img.mimg')) {
        // only printed in the PDF when the image is missing: hidden
        s.classList.add('mhide');
      }
      // how the argument is printed in the PDF: {\small #3}, \caption{#3}
      const sty = M && M.argsty && M.argsty[mi];
      if (sty) {
        if (sty.size) s.style.fontSize = DECL_SIZE[sty.size] + 'em';
        if (sty.italic) s.style.fontStyle = 'italic';
        if (sty.caption) {
          s.classList.add('mcap');
          const key = figKey(n, M);
          const pre = el('span', 'noread capname');
          pre.append(capLabel('Figura', key));
          pre.dataset.key = key;
          pre.contentEditable = 'false';
          // like \caption: centered if it fits on one line, otherwise justified
          const cw = el('span', 'capwrap');
          cw.append(pre, s);
          if (!sty.size) capStyle(cw);
          renderInl(a.c, s);
          e.append(cw);
          return;
        } else if (M.centered) s.classList.add('mcentered');
      }
      renderInl(a.c, s);
      e.append(s);
    } else {
      const r = el('span', 'mraw', a.opt ? `[${a.raw}]` : a.raw);
      e.append(r);
    }
  });
  return e;
}
// any other macro: its definition drawn as printed, with the text arguments editable
function drawMacro(e, n) {
  e.classList.add('tv');
  const slot = (k, again) => {
    const a = n.args[k];
    const s = el('span', again ? '' : 'marg');
    if (!again) { s.contentEditable = 'true'; s.dataset.ai = k; }
    renderInl(a.c, s);
    return s;
  };
  if (n.name === '\\footnote') {
    // the number in the text; the note itself opens on click
    e.classList.add('fnote');
    e.append(el('sup', 'fn-n'));
    n.args.forEach((a, k) => { if (a.c) e.append(slot(k)); });
    return e;
  }
  const src = n.name + n.args.map((a, k) => (a.opt ? `[${a.raw}]` : `{${a.c ? slotTex(k) : a.raw}}`)).join('');
  const body = el('span', 'tv-body');
  const r = texInto(body, src, { slot });
  const texts = n.args.map((a, k) => (a.c ? String(k) : null)).filter(k => k != null);
  if (r.bad && texts.some(k => !r.used.has(k))) {
    body.textContent = '';
    for (const k of texts) body.append(slot(k));
  } else {
    // an argument the macro doesn't print must not get lost when reading back
    for (const k of texts) if (!r.used.has(k)) { const h = slot(k); h.classList.add('mhide'); body.append(h); }
  }
  if (r.par) e.classList.add('mblock');
  if (n.name.slice(1) in TV_SILENT) e.classList.add('silent');
  e.append(body);
  return e;
}
function renderAtom(a) {
  const s = el('span', 'atom k-' + a.kind);
  s.contentEditable = 'false';
  s.dataset.src = a.src;
  s.dataset.kind = a.kind;
  if (a.d != null) s.dataset.d = a.d;
  paintAtom(s);
  return s;
}
function paintAtom(s) {
  const src = s.dataset.src, kind = s.dataset.kind;
  s.textContent = ''; s.classList.remove('err', 'silent'); delete s.dataset.bad;
  // drawn as printed; what prints nothing disappears (¶ shows its code)
  const draw = () => {
    const r = texInto(s, src);
    if (r.bad) s.dataset.bad = '1';
    if (!r.visible) { s.textContent = src.trim(); s.classList.add('silent'); }
    if (r.par) s.classList.add('ablock');
  };
  switch (kind) {
    case 'math': katexInto(s, stripMath(src), false); break;
    case 'dmath': katexInto(s, stripMath(src), true); break;
    case 'ce': katexInto(s, src, false); break;
    case 'si': s.textContent = siText(src); break;
    case 'sym': s.textContent = s.dataset.d; break;
    case 'br': s.append(document.createElement('br')); break;
    case 'env': {
      const r = texInto(s, src);
      if (r.bad) { s.dataset.bad = '1'; s.textContent = ''; s.append(el('span', 'pdf-wait', kindName(src))); }
      break;
    }
    case 'ref': case 'cmd': case 'img': draw(); break;
    default: s.textContent = src;
  }
}

// \item[\textbf{A}] -> "A": what the label prints (formatting goes to a class)
function markerText(t) {
  const f = document.createElement('span');
  texInto(f, t);
  return f.textContent.trim() || t.replace(/\\[a-zA-Z]+\*?|[{}]/g, '').trim();
}

function listMarker(list, n) {
  const env = list.dataset.kind || list.dataset.env, opt = list.dataset.opt || '';
  if (env === 'itemize' || env === 'compactitem') return list.dataset.depth % 2 ? '–' : '•';
  if (env === 'description') return '';
  // label=\textbf{\arabic*.}, label=(\alph*): its value with balanced braces,
  // the formatting commands dropped (the marker is plain text)
  let style = 'arabic', pre = '', post = '.';
  const k = opt.search(/label\s*=/);
  if (k >= 0) {
    let j = opt.indexOf('=', k) + 1, d = 0, v = '';
    while (j < opt.length && /\s/.test(opt[j])) j++;
    for (; j < opt.length; j++) {
      const c = opt[j];
      if (c === '{') d++; else if (c === '}') { if (!d) break; d--; } else if ((c === ',' || c === ']') && !d) break;
      v += c;
    }
    const mm = v.match(/\\(Alph|alph|roman|Roman|arabic)\*/);
    if (mm) {
      style = mm[1];
      const plain = t => t.replace(/\\(textbf|textit|emph|textsf|textup|bfseries|itshape|sffamily|upshape|normalfont)\b/g, '').replace(/[{}]/g, '');
      const parts = v.split(mm[0]);
      pre = plain(parts[0]); post = plain(parts[1] || '');
    }
  }
  const roman = k => { const v = [[10, 'x'], [9, 'ix'], [5, 'v'], [4, 'iv'], [1, 'i']]; let r = ''; for (const [a, s] of v) while (k >= a) { r += s; k -= a; } return r; };
  const f = { Alph: String.fromCharCode(64 + n), alph: String.fromCharCode(96 + n), roman: roman(n), Roman: roman(n).toUpperCase(), arabic: String(n) }[style];
  return pre + f + post;
}

// the space between two commands that open their own paragraph isn't printed
function tidyGaps(e) {
  const block = x => x && x.nodeType === 1 && (x.classList.contains('mblock') || x.classList.contains('ablock') || x.classList.contains('k-dmath'));
  for (const t of [...e.childNodes]) {
    if (t.nodeType !== 3 || t.data.trim() || !(block(t.previousSibling) || block(t.nextSibling))) continue;
    const g = el('span', 'decl-run gap');
    t.before(g);
    g.append(t);
  }
}

// anything the user can type into or that is drawn right in the text?
function hasText(nodes) {
  return (nodes || []).some(n => (n.t === 'text' ? n.v.trim() : n.t === 'macro' ? !(n.name.slice(1) in TV_SILENT) : n.t === 'atom' ? !['cmd', 'env', 'layout', 'comment', 'br'].includes(n.kind) : hasText(n.c)));
}
// what a block is, in words (never its code)
function kindName(src) {
  if (/\\begin\{(tabular|tabularx|longtable|xltabular|table)/.test(src)) return 'Table';
  if (/\\begin\{(tikzpicture|picture|circuitikz|forest)|\\tikz/.test(src)) return 'Drawing';
  if (/\\begin\{figure/.test(src)) return 'Figure';
  if (/\\begin\{(verbatim|Verbatim|lstlisting|minted)/.test(src)) return 'Code listing';
  if (/\\tableofcontents/.test(src)) return 'Table of contents';
  if (/\\maketitle/.test(src)) return 'Title';
  if (/\\(print)?bibliography/.test(src)) return 'Bibliography';
  return 'Block';
}
// shows the block as it is in the compiled PDF; until there is one, `other`
function fromPdf(w, b, other) {
  w.dataset.crop = b.id;
  w._other = other;
  if (!drawCrop(w, b)) other();
}
// \maketitle of the standard classes, from \title, \author and \date
function drawTitle(w) {
  const src = S.blocks.filter(x => x.kind !== 'comment').map(x => x.src).join('');
  const get = c => { const m = src.match(new RegExp('\\\\' + c + '\\s*(?=\\{)')); if (!m) return null; const i = m.index + m[0].length, e = tvClose(src, i); return e < 0 ? null : src.slice(i + 1, e); };
  const t = get('title');
  if (t == null) return false;
  const f = el('div', 'doc-title');
  for (const [c, v] of [['dt-t', t], ['dt-a', get('author')], ['dt-d', get('date')]]) {
    if (v == null) continue;
    const d = el('div', c);
    if (!texInto(d, v).bad) f.append(d);
  }
  w.append(f);
  return true;
}
function waiting(w, b) { w.append(el('div', 'pdf-wait', kindName(b.src) + ' · compile to see it here')); }

function textBlock(b) {
  const tag = b.kind === 'heading' ? 'h' + Math.min(Math.max(b.level, 1), 5) : b.kind === 'item' ? 'div' : 'p';
  const e = el(tag, 'blk ' + b.kind);
  e.dataset.id = b.id;
  if (b.locked) {
    e.classList.add('locked');
    e.title = 'Double-click to edit this passage in the source.';
    fromPdf(e, b, () => { texInto(e, b.src); });
    return e;
  }
  if (b.kind === 'heading' && b.env.endsWith('*')) e.classList.add('star');
  if (b.kind === 'heading') {
    e.dataset.h = b.env.replace(/\*$/, '');
    // preamble \titleformat: heading size and color as in the PDF
    // (the numberless form, \section*, may have a \titleformat of its own)
    const st = S.styles || {}, base = st['#' + b.env.replace(/\*$/, '')];
    const tf = b.env.endsWith('*') && st['#' + b.env] ? { ...base, ...st['#' + b.env], before: (base || {}).before, after: (base || {}).after } : base;
    if (tf) {
      e.classList.add('tf');
      if (tf.before != null) { e.style.setProperty('--hb', tf.before); e.style.setProperty('--ha', tf.after); e.classList.add('sp'); }
      if (tf.size) e.style.setProperty('--hsize', { Huge: 2.272, huge: 1.894, LARGE: 1.578, Large: 1.315, large: 1.096, normalsize: 1, small: 0.913 }[tf.size] + 'em');
      if (tf.pt) e.style.setProperty('--hsize', `calc(${tf.pt} * var(--pt))`);
      if (tf.color) e.style.color = tf.color;
      if (tf.bold === false) e.style.fontWeight = '400';
      if (tf.rule) { e.style.borderBottom = `calc(${tf.rule} * var(--pt)) solid color-mix(in srgb, currentColor 40%, white)`; e.style.paddingBottom = 'calc(2 * var(--pt))'; }
      if (tf.drawn) {
        // drawn by a macro of the document (panel, box): the PDF's picture of
        // it, and the plain text to edit while the caret is in it
        e.classList.add('drawn');
        const pic = el('div', 'hcrop noread');
        pic.contentEditable = 'false';
        e.append(pic);
        fromPdf(pic, b, () => { pic.textContent = ''; });
      }
    }
  }
  // leading \noindent: no indent, as in the PDF
  const first = (b.inl || []).find(n => n.t !== 'text' || n.v.trim());
  if (first && first.t === 'atom' && /^\\noindent\b/.test(first.src)) e.classList.add('noind');
  e.contentEditable = 'true';
  renderInl(b.inl, e);
  tidyGaps(e);
  if (b.inl && b.inl.length === 1 && b.inl[0].t === 'macro' && !e.firstChild.classList.contains('tv')) e.firstChild.classList.add('solo');
  if (b.kind === 'para' && !hasText(b.inl)) {
    // only commands: cut out of the PDF if they draw something, else nothing to show
    if (e.querySelector('.atom[data-bad]')) {
      const w = el('div', 'raw');
      w.dataset.id = b.id;
      // pictures come from their files: the PDF is compiled with empty frames
      if (/\\includegraphics\b/.test(b.src)) {
        const f = el('div', 'tv-pic');
        if (!texInto(f, b.src).bad) { w.append(f); return w; }
      }
      fromPdf(w, b, () => { w.classList.add('silent'); });
      return w;
    }
    if (!e.querySelector('.atom:not(.silent):not(.k-layout):not(.k-comment)')) e.classList.add('silent');
  }
  return e;
}

// LaTeX 11pt body: \small = 10 pt, \footnotesize = 9 pt...
const DECL_SIZE = { tiny: 0.548, scriptsize: 0.73, footnotesize: 0.822, small: 0.913, normalsize: 1, large: 1.096, Large: 1.315, LARGE: 1.578 };
const DECL_ALIGN = { raggedright: 'left', centering: 'center', raggedleft: 'right' };

function envBox(b) {
  const newlist = S.styles['#newlist:' + b.env];
  if (LISTS.includes(b.env) || newlist) {
    const l = el('div', 'list ' + b.env);
    l.dataset.env = b.env; l.dataset.opt = b.opt || ''; l.dataset.count = 0; l.dataset.begin = b.id;
    // list spacing (pt), as in enumitem/LaTeX: 11pt body -> topsep 9, itemsep+parsep 9
    if (newlist) l.dataset.kind = newlist;
    const o = [S.styles['#list:*'], S.styles['#list:' + b.env], b.opt].filter(Boolean).join(',');
    if (!b.opt) l.dataset.opt = S.styles['#list:' + b.env] || '';
    const last = re => { const m = [...o.matchAll(re)].pop(); return m && parseFloat(m[1]); };
    const lm = last(/leftmargin\s*=\s*([\d.]+)em/g);
    if (lm != null) l.style.setProperty('--lm', lm + 'em');
    let top = 9, gap = 9;
    if (/\bnosep\b/.test(o)) { top = 0; gap = 0; } else if (/\bnoitemsep\b/.test(o)) gap = 0;
    const is = last(/itemsep\s*=\s*([\d.]+)pt/g), ps = last(/parsep\s*=\s*([\d.]+)pt/g), ts = last(/topsep\s*=\s*([\d.]+)pt/g);
    if (is != null) gap = is + (ps ?? (/\bnosep\b/.test(o) ? 0 : 4.5));
    if (ts != null) top = ts;
    l.style.setProperty('--topsep', top);
    l.style.setProperty('--itemgap', gap);
    return { wrap: l, body: l };
  }
  let st = S.styles[b.env] || inlineStyle(b) || {};
  // the variant for this use: by its first argument ([uma]) or by a boolean
  // the environments around it turned on (vcontexto)
  if (st.byarg) { const a0 = (b.args || [])[0]; const v = a0 && st.byarg[(a0.v || '').trim()]; if (v) st = v; }
  if (st.bybool) st = TV_BOOLS.has(st.bybool.name) ? st.bybool.on : st.bybool.off;
  const w = el('div', 'env');
  w.dataset.env = b.env;
  w.dataset.begin = b.id;
  if (b.env === 'minipage') {
    const m = b.src.match(/\{\s*([0-9.]*)\s*\\(?:linewidth|textwidth|columnwidth|hsize)\s*\}/);
    w.dataset.width = m ? (m[1] ? parseFloat(m[1]) : 1) : 1;
    w.classList.add('col');
  }
  if (st.colframe) w.style.setProperty('--frame', st.colframe);
  if (st.colback) w.style.setProperty('--bg-env', st.colback);
  if (st.colbacktitle) w.style.setProperty('--tbg', st.colbacktitle);
  if (st.coltitle) w.style.setProperty('--tcol', st.coltitle);
  if (st.bar) w.classList.add('bar');
  if (st.tcb) {
    // tcolorbox measurements (pt), so page mode draws the box as in the PDF
    w.classList.add('tcb');
    const rule = st.boxrule ?? 1.42;
    const vars = {
      '--trule': st.toprule ?? rule, '--brule': st.bottomrule ?? rule, '--lrule': st.leftrule ?? rule, '--rrule': st.rightrule ?? rule,
      '--arc': st.arc ?? 2.85, '--boxsep': st.boxsep ?? 2.85, '--pl': st.left ?? 11.38, '--pr': st.right ?? 11.38,
      '--ptop': st.top ?? 5.69, '--pbot': st.bottom ?? 5.69, '--ttop': st.toptitle ?? 0, '--tbot': st.bottomtitle ?? 0,
      '--bskip': st.before_skip ?? 4.1, '--askip': st.after_skip ?? 4.1,
    };
    if (st.frame_hidden) Object.assign(vars, { '--trule': 0, '--brule': 0, '--lrule': 0, '--rrule': 0 });
    for (const [k, v] of Object.entries(vars)) w.style.setProperty(k, v);
    if (st.boxedtitle) {
      // the title as a tab on the top edge (attach boxed title to top left)
      w.classList.add('boxedtitle');
      for (const [k, v] of Object.entries({ '--tx': st.title_x ?? 0, '--ty': st.title_y ?? 0, '--tarc': st.title_arc ?? 2.85, '--tpl': st.title_left ?? 4, '--tpr': st.title_right ?? 4, '--tpt': st.title_top ?? 1, '--tpb': st.title_bottom ?? 1 })) w.style.setProperty(k, v);
    }
  }
  // a plain environment of the preamble (a label, columns): not a box
  const known = Object.keys(st).length > 0 && !st.plain;
  if (!known && (DECL_SIZE[b.env] || DECL_ALIGN[b.env])) {
    // \begin{small}, \begin{centering}...: only changes the font size or alignment of its contents
    w.classList.add('plain', 'decl');
    w.dataset.decl = b.env;
  }
  if (!known && ['document', 'center', 'flushleft', 'flushright', 'minipage', 'multicols', 'multicols*', 'small', 'footnotesize', 'quote', 'quotation', 'adjustwidth'].includes(b.env)) {
    w.classList.add('plain');
    if (b.env === 'center') w.classList.add('center');
    if (b.env === 'quote' || b.env === 'quotation') w.classList.add('quote');
  }
  const h = el('div', 'env-h');
  h.contentEditable = 'false';
  const title = el('span', 'env-t');
  const tex = st.tcb ? st.titletex : st.theorem ? `{\\bfseries ${st.theorem}}` : null;
  if (tex != null) envTitle(title, tex, st, b);
  h.append(title);
  h.append(el('span', 'envname', b.env));
  // \newenvironment that isn't a box but prints its arguments: \textbf{#1}\par
  // (columns environments set things up, they print nothing of their own)
  const op0 = !known && !st.cols && (st.opening != null ? { nargs: st.nargs || 0, optarg: st.optarg, body: st.opening } : ((b.args && b.args.length) || st.plain) && (S.styles['#envs'] || {})[b.env]);
  if (op0) {
    envTitle(title, op0.body.replace(/\\begin\{[^}]*\}(\[[^\]]*\]|\{[^{}]*\})*/g, ''), op0, b);
    if (title.textContent.trim()) h.classList.add('opening');
  }
  if (tex == null && !h.classList.contains('opening')) h.classList.add('notitle');
  if (st.fonttitle) applyDecls(title, st.fonttitle);
  h.dataset.id = b.id;
  const body = el('div', 'env-b');
  if (w.dataset.decl) {
    if (DECL_SIZE[b.env]) body.style.fontSize = DECL_SIZE[b.env] + 'em';
    if (DECL_ALIGN[b.env]) { body.style.textAlign = DECL_ALIGN[b.env]; body.classList.add('noindent', 'aligned'); }
  }
  if (st.fontupper) applyDecls(body, st.fontupper);
  // columns as in the PDF: \begin{multicols}{2}, \columnsep, adjustwidth, \multicolsep
  const mc = b.env.startsWith('multicols') && (b.src.match(/^\s*\\begin\{multicols\*?\}\s*\{(\d)\}/) || [])[1];
  const cols = st.cols || (mc ? +mc : 0);
  if (cols > 1) {
    body.classList.add('cols');
    body.style.columnCount = cols;
    body.style.columnGap = `calc(${st.colsep ?? 10} * var(--pt, 1.33px))`;
  }
  if (st.ml != null) body.style.paddingLeft = `calc(${st.ml} * var(--pt, 1.33px))`;
  if (st.mr != null) body.style.paddingRight = `calc(${st.mr} * var(--pt, 1.33px))`;
  if (st.colskip != null) { w.style.marginTop = `calc(${st.colskip} * var(--pt, 1.33px))`; w.style.marginBottom = `calc(${st.colskip} * var(--pt, 1.33px))`; }
  if (st.border) {
    // the frame the style draws around the columns, at the padding's distance
    const pt = v => `calc(${v} * var(--pt, 1.33px))`, pad = st.ml ?? 0;
    Object.assign(body.style, { border: `${pt(st.borderw)} solid ${st.border}`, borderRadius: pt(st.borderarc), paddingTop: pt(pad), paddingBottom: pt(pad) });
    if (st.colskip != null) { w.style.marginTop = pt(st.colskip - pad); w.style.marginBottom = pt(st.colskip - pad); }
  }
  if (!known) w.classList.add('plain');
  // fixed text of the box, before and after what is typed in it
  if (st.list) body.dataset.kind = st.list;
  for (const [k, pos] of [['before_upper', 0], ['after_upper', 1]]) {
    if (!st[k]) continue;
    const list = st[k].match(/^\\begin\{([^}]*)\}/);
    if (list) { body.dataset.kind = S.styles['#newlist:' + list[1]] || list[1]; continue; }
    const x = tvExpand({ n: st.nargs || 0, opt: st.optarg, body: st[k] }, b.args || []);
    const e = el('span', 'env-fixed noread pgx-keep');
    e.contentEditable = 'false';
    if (x && texInto(e, x.tex).visible) { if (pos) body._after = e; else body.append(e); }
  }
  w.append(h, body);
  return { wrap: w, body };
}

// title of a box, with its argument typed right there when it is plain text
// \begin{tcolorbox}[options in the text]
function inlineStyle(b) {
  if (b.env !== 'tcolorbox') return null;
  const o = b.args && b.args.find(a => a.opt);
  return (S.styles['#inline'] || {})[o ? o.v : ''] || null;
}
function envTitle(node, tex, st, b) {
  const args = (b.args || []).map((a, k) => ({ ...a, v: /[\\{}$%#&~^_`]/.test(a.v) || !a.v.trim() ? a.v : slotTex(k) }));
  const x = tvExpand({ n: st.nargs || 0, opt: st.optarg, body: tex }, args);
  if (!x) return;
  texInto(node, x.tex, {
    slot: (k, again) => {
      const a = b.args[k];
      const e = el('span', again ? '' : 'targ', a.v);
      if (!again) { e.contentEditable = 'plaintext-only'; e.spellcheck = false; e.dataset.k = k; }
      return e;
    },
  });
}
function commitTitle(t) {
  const h = t.closest('.env-h'), b = h && S.blocks[+h.dataset.id], a = b && b.args && b.args[+t.dataset.k];
  const v = t.textContent.replace(/\s+/g, ' ').trim();
  if (!a || v === a.v.replace(/\s+/g, ' ').trim()) return;
  // offsets are in bytes
  const by = new TextEncoder().encode(b.src), dec = new TextDecoder();
  const src = dec.decode(by.slice(0, a.s - b.start)) + v.replace(/\\/g, '\\textbackslash{}').replace(/[%&#_$]/g, '\\$&') + dec.decode(by.slice(a.e - b.start));
  op('raw', { id: b.id, src });
}

function rawBlock(b) {
  const w = el('div', 'raw ' + b.kind);
  w.dataset.id = b.id;
  if (b.kind === 'math') {
    const m = el('div');
    const src = b.src.trim();
    if (!katexInto(m, src.startsWith('\\[') || src.startsWith('$$') ? stripMath(src) : src.replace(/\\label\{[^}]*\}/g, ''), true)) { fromPdf(w, b, () => w.append(m)); return w; }
    w.append(m);
    return w;
  }
  const html = () => {
    const f = el('div', 'figbody');
    const cap = /^table/.test(b.env) ? 'Tabela' : 'Figura';
    if (b.env !== 'verbatim' && !texInto(f, b.src, { capname: cap }).bad) { w.append(f); return; }
    if (!b.table) { waiting(w, b); return; }
    const t = el('table');
    for (const row of b.table) {
      const tr = el('tr');
      for (const c of row) {
        const td = el('td');
        if (c.span > 1) td.colSpan = c.span;
        renderInl(c.inl, td);
        td.querySelectorAll('[contenteditable]').forEach(x => x.removeAttribute('contenteditable'));
        tr.append(td);
      }
      t.append(tr);
    }
    w.append(t);
  };
  // pictures come from their files (the PDF is compiled with them as empty frames)
  if (/\\includegraphics/.test(b.src)) {
    const f = el('div');
    if (texInto(f, b.src).bad && !b.table) fromPdf(w, b, () => waiting(w, b)); else html();
  } else fromPdf(w, b, html);
  return w;
}

// definitions an environment makes for its contents, on top of the outer ones
function envScope(env, outer) {
  const sc = ((S.styles || {})['#scoped'] || {})[env];
  if (!sc) return outer;
  const defs = { ...outer.defs, ...sc.defs };
  // (a local \includegraphics is not expanded: texview adds its options)
  return { defs, envcode: { ...outer.envcode, ...sc.envcode } };
}

// booleans an environment turns on for what is inside it: \booltrue{x} in its
// opening code, its \AtBeginEnvironment hook and its box's code
// code without the definitions written inside it (their code runs later,
// when what they define is used)
function stripDefs(code) {
  const re = /\\(?:(?:Renew|New|Declare|Provide)Document(?:Environment|Command)|(?:re)?newenvironment|(?:re)?newcommand|providecommand|def\\[a-zA-Z@]+|gdef\\[a-zA-Z@]+|apptocmd|pretocmd|patchcmd)\*?/g;
  let out = '', i = 0, m;
  while ((m = re.exec(code))) {
    out += code.slice(i, m.index);
    let j = m.index + m[0].length;
    // its arguments: {name}{spec}[n][default]{begin}{end}
    for (let k = 0; k < 6; k++) {
      while (/\s/.test(code[j] || '')) j++;
      if (code[j] === '{' || code[j] === '[') { const e = tvClose(code, j); if (e < 0) break; j = e + 1; } else if (code[j] === '\\' && k === 0) { const n = code.slice(j).match(/^\\[a-zA-Z@]+/); j += n ? n[0].length : 1; } else break;
    }
    i = j; re.lastIndex = j;
  }
  return out + code.slice(i);
}

function envBools(env, outer) {
  const st = S.styles || {};
  const code = stripDefs([((st['#envcode'] || {})[env] || {}).begin, (st['#atbegin'] || {})[env], (st[env] || {}).before_upper].filter(Boolean).join(''));
  const b = new Set(outer);
  for (const m of code.matchAll(/\\(booltrue|boolfalse)\s*\{([^{}]*)\}/g)) { if (m[1] === 'booltrue') b.add(m[2].trim()); else b.delete(m[2].trim()); }
  return b;
}

function renderDoc(focus) {
  const page = $('#page');
  const doc = $('#doc');
  const top = doc.scrollTop;
  page.textContent = '';
  keyBlocks();
  const stack = [page];
  const boolStack = [new Set()];
  TV_BOOLS = boolStack[0];
  const scopeStack = [{ defs: {}, envcode: {} }];
  TV_SCOPE = scopeStack[0];
  const msc = (S.styles || {})['#macroscoped'] || {};
  for (const b of S.blocks) {
    const cur = stack[stack.length - 1];
    // \PASPrepararExemplos: redefines macros from here on, at this level
    const callm = b.src && /^\s*\\([a-zA-Z@]+)/.exec(b.src);
    if (callm && msc['\\' + callm[1]] && (b.kind === 'cmd' || b.kind === 'para')) {
      TV_SCOPE = { defs: { ...TV_SCOPE.defs, ...msc['\\' + callm[1]] }, envcode: TV_SCOPE.envcode };
      scopeStack[scopeStack.length - 1] = TV_SCOPE;
    }
    switch (b.kind) {
      case 'blank': break;
      case 'comment': { const c = el('div', 'comment', b.src.replace(/\n$/, '')); c.dataset.id = b.id; cur.append(c); break; }
      case 'para': case 'heading': case 'item': {
        if (b.kind === 'para' && isGlue(b) && spaceOf(b.src)) { cur.append(spacerBlock(b)); break; }
        if (b.kind === 'para' && isGlue(b)) {
          // only \par, \noindent, \hfill...: invisible (shown in ¶ mode)
          const g = el('div', 'glue', b.src.trim());
          g.dataset.id = b.id;
          cur.append(g);
          break;
        }
        const e = textBlock(b);
        if (b.kind === 'item' && cur.classList.contains('list')) {
          cur.dataset.count = +cur.dataset.count + 1;
          cur.dataset.depth = stack.filter(x => x.classList && x.classList.contains('list')).length - 1;
          e.dataset.marker = b.opt != null ? markerText(b.opt) : listMarker(cur, +cur.dataset.count);
          if (b.opt != null && /\\(textbf|bfseries)/.test(b.opt)) e.classList.add('mbold');
        } else if (b.kind === 'item' && cur.dataset.kind) {
          cur.dataset.count = +(cur.dataset.count || 0) + 1;
          e.dataset.marker = cur.dataset.kind === 'enumerate' ? cur.dataset.count + '.' : '•';
        }
        cur.append(e);
        break;
      }
      case 'begin': { const { wrap, body } = envBox(b); cur.append(wrap); stack.push(body); boolStack.push(envBools(b.env, TV_BOOLS)); TV_BOOLS = boolStack[boolStack.length - 1]; scopeStack.push(envScope(b.env, TV_SCOPE)); TV_SCOPE = scopeStack[scopeStack.length - 1]; break; }
      case 'end': if (stack.length > 1) {
        boolStack.pop(); TV_BOOLS = boolStack[boolStack.length - 1];
        scopeStack.pop(); TV_SCOPE = scopeStack[scopeStack.length - 1];
        const body = stack.pop();
        if (body._after) body.append(body._after);
        const w = body.classList.contains('list') ? body : body.parentElement;
        w.dataset.end = b.id;
      } break;
      case 'raw': case 'math': cur.append(rawBlock(b)); break;
      case 'cmd': {
        const c = el('div', 'cmd');
        c.dataset.id = b.id;
        if (/^\\(newpage|clearpage|cleardoublepage|pagebreak)\b/.test(b.src.trim())) {
          c.classList.add('pbreak');
          c.append(el('span', 'pb-label', 'Page break'));
        } else if (b.env === 'input' || b.env === 'include') {
          c.classList.add('incl');
          c.append(el('span', '', (b.target || braceArgs(b.src)[0] || '').split('/').pop().replace(/\.tex$/, '')));
          if (b.target) {
            const o = el('button', 'tb wide open', 'Open');
            o.onclick = ev => { ev.stopPropagation(); openFile(b.target); };
            c.append(o);
          }
        } else if (/^\\(maketitle|tableofcontents|listof\w+|printbibliography|bibliography|printindex)\b/.test(b.src.trim())) {
          c.className = 'raw';
          fromPdf(c, b, () => {
            const title = /^\\maketitle/.test(b.src.trim());
            const nx = title && S.blocks.slice(b.id + 1).find(x => x.kind !== 'blank' && x.kind !== 'comment');
            // the cut-out of the table of contents already has the title
            if (nx && /^\\tableofcontents/.test(nx.src.trim()) && (PG.crops.get(nx.key) || []).length) c.classList.add('silent');
            else if (!title || !drawTitle(c)) waiting(c, b);
          });
        } else c.classList.add('setup'); // settings: nothing printed
        c.append(el('span', 'codesrc', b.src.trim().split('\n')[0]));
        cur.append(c);
        break;
      }
    }
  }
  if (!S.blocks.length) page.append(el('div', 'empty-doc', 'Empty file.'));
  groupRows(page);
  doc.scrollTop = top;
  hooks.render.forEach(f => f());
  if (focus) setFocus(focus);
  renderSource();
}

// consecutive minipages (with \hfill, \par\noindent between them) become a row of columns
function groupRows(root) {
  const isMini = e => e && e.classList && e.classList.contains('env') && e.dataset.env === 'minipage';
  const containers = [root, ...root.querySelectorAll('.env-b, .list')];
  for (const c of containers) {
    let kids = [...c.children];
    for (let i = 0; i < kids.length; i++) {
      if (!isMini(kids[i])) continue;
      const run = [kids[i]];
      let j = i + 1;
      while (j < kids.length) {
        if (kids[j].classList.contains('glue')) { j++; continue; }
        if (isMini(kids[j])) { run.push(kids[j]); j++; continue; }
        break;
      }
      const row = el('div', 'row');
      // \par\noindent\hfill before: the (single-column) row is right-aligned
      const pv = kids[i].previousElementSibling;
      if (pv && pv.classList.contains('glue') && pv.textContent.includes('\\hfill')) row.dataset.align = 'right';
      kids[i].before(row);
      // glue before and after the row stays outside (invisible); the columns go in
      for (const m of run) {
        const w = (m.dataset.width && parseFloat(m.dataset.width)) || 1;
        m.style.flex = `0 0 ${(w * 100).toFixed(1)}%`;
        row.append(m);
      }
      kids = [...c.children];
      i = kids.indexOf(row);
    }
  }
}

// Vertical space (\vspace, \medskip...): drawn with the height it will have in the PDF.
const SKIP_PT = { smallskip: 3, medskip: 6, bigskip: 12 };
function geom() { return (typeof PG !== 'undefined' && PG.layout && PG.layout.geom) || { fs: 10.95, bs: 13.6 }; }
function spaceOf(src) {
  const t = src.trim();
  let m = t.match(/^\\(small|med|big)skip$/);
  if (m) return { lines: SKIP_PT[m[1] + 'skip'] / geom().bs, std: true };
  m = t.match(/^\\vspace\*?\{\s*(-?[\d.]*)\s*(\\baselineskip|cm|mm|pt|bp|em|ex|in)\s*\}$/);
  if (!m) return null;
  const v = m[1] === '' ? 1 : m[1] === '-' ? -1 : parseFloat(m[1]);
  // \vspace{0pt} (top of the columns) is not a space: stays invisible
  if (isNaN(v) || v === 0) return null;
  if (m[2] === '\\baselineskip') return { lines: v };
  const g = geom();
  const pt = v * { cm: 28.4528, mm: 2.84528, pt: 1, bp: 1.00375, in: 72.27, em: g.fs, ex: g.fs * 0.43 }[m[2]];
  return { lines: pt / g.bs };
}
function linesLabel(l) {
  const r = Math.round(l * 100) / 100;
  return r + (Math.abs(r) === 1 ? ' line' : ' lines');
}
function spacerBlock(b) {
  const sp = spaceOf(b.src);
  const e = el('div', 'vsp');
  e.dataset.id = b.id;
  e.dataset.lines = sp.lines;
  e.contentEditable = 'false';
  e.style.height = `calc(${Math.max(0, sp.lines).toFixed(3)} * var(--bs))`;
  if (sp.lines < 0) e.classList.add('neg');
  e.title = 'Vertical space. Drag the bottom edge to resize; click to select.';
  e.append(el('span', 'vsp-l', (sp.lines < 0 ? 'shrink ' : '↕ ') + linesLabel(Math.abs(sp.lines))), el('div', 'vsp-h'));
  return e;
}

// identifies a block by its source (ids change when blocks are added or removed)
function keyBlocks() {
  const seen = new Map();
  for (const b of S.blocks) { const k = b.src.trim(), n = seen.get(k) || 0; seen.set(k, n + 1); b.key = n + '\n' + k; }
}

function isGlue(b) {
  return (b.inl || []).length > 0 && b.inl.every(n => (n.t === 'text' && !n.v.trim()) || (n.t === 'atom' && n.kind === 'layout'));
}

const hooks = { render: [], state: [], open: [], op: [] };

// Font size proportional to the page: the book's text block is ~41 "em" wide
// (16 cm at 11pt), so lines break much like in the PDF.
function fitFont() {
  const page = $('#page');
  if (!page || document.body.classList.contains('pageview')) return; // page mode: PDF measurements
  const cs = getComputedStyle(page);
  const w = page.clientWidth - parseFloat(cs.paddingLeft) - parseFloat(cs.paddingRight);
  const px = Math.max(12, Math.min(19, w / 41));
  page.style.fontSize = px.toFixed(2) + 'px';
}
window.addEventListener('resize', fitFont);
document.addEventListener('DOMContentLoaded', () => { fitFont(); new ResizeObserver(fitFont).observe($('#doc')); });
// The properties bar may take a second line when a block is selected. The text
// must stay under the mouse, or the click that selected it lands somewhere else.
document.addEventListener('DOMContentLoaded', () => {
  let h = $('#props').offsetHeight;
  new ResizeObserver(() => {
    const n = $('#props').offsetHeight;
    if (n !== h) $('#doc').scrollTop += n - h;
    h = n;
  }).observe($('#props'));
});

function replaceBlock(id) {
  const old = $(`#page .blk[data-id="${id}"]`);
  const b = S.blocks[id];
  if (!old || !b || !b.inl) return;
  const had = old.contains(document.activeElement);
  const off = had ? getFlat(old) : null;
  const e = textBlock(b);
  if (old.dataset.marker) e.dataset.marker = old.dataset.marker;
  old.replaceWith(e);
  if (had && off != null) setFlat(e, off);
}

// -------------------------------------------- caret ("flat" offset)
function acceptText(n, blk) {
  const host = n.parentElement && n.parentElement.closest('[contenteditable]');
  if (!host || host.getAttribute('contenteditable') !== 'true' || !blk.contains(host)) return false;
  // float figure drawn (on screen only) inside this paragraph: not part of it
  const slot = n.parentElement.closest('.fslot');
  return !(slot && blk.contains(slot));
}
function textNodes(blk) {
  const w = document.createTreeWalker(blk, NodeFilter.SHOW_TEXT, {
    acceptNode: n => (acceptText(n, blk) ? NodeFilter.FILTER_ACCEPT : NodeFilter.FILTER_REJECT),
  });
  const out = []; let n;
  while ((n = w.nextNode())) out.push(n);
  return out;
}
function getFlat(blk) {
  const sel = getSelection();
  if (!sel.rangeCount) return null;
  const r = sel.getRangeAt(0);
  if (!blk.contains(r.startContainer)) return null;
  let sum = 0;
  const pt = document.createRange();
  pt.setStart(r.startContainer, r.startOffset);
  for (const t of textNodes(blk)) {
    if (t === r.startContainer) return sum + r.startOffset;
    if (pt.comparePoint(t, 0) < 0) sum += t.length; else return sum;
  }
  return sum;
}
function flatLen(blk) { return textNodes(blk).reduce((a, t) => a + t.length, 0); }
function setFlat(blk, off) {
  const sel = getSelection();
  const r = document.createRange();
  let placed = false;
  for (const t of textNodes(blk)) {
    if (off <= t.length) { r.setStart(t, off); placed = true; break; }
    off -= t.length;
  }
  if (!placed) { r.selectNodeContents(blk); r.collapse(false); }
  r.collapse(true);
  const host = (r.startContainer.nodeType === 3 ? r.startContainer.parentElement : r.startContainer).closest('[contenteditable="true"]') || blk;
  host.focus({ preventScroll: true });
  sel.removeAllRanges();
  sel.addRange(r);
  const rect = (r.getClientRects()[0] || blk.getBoundingClientRect());
  const d = $('#doc').getBoundingClientRect();
  if (rect.top < d.top + 40 || rect.bottom > d.bottom - 40) blk.scrollIntoView({ block: 'center' });
}
function setFocus(f) {
  if (!f) return;
  const blk = $(`#page .blk[data-id="${f.id}"]`);
  if (blk) { setFlat(blk, f.offset); S.lastId = f.id; syncStyleSelect(); }
}
function curBlock() {
  const sel = getSelection();
  if (!sel.rangeCount) return null;
  const n = sel.getRangeAt(0).startContainer;
  const e = (n.nodeType === 3 ? n.parentElement : n);
  return e && e.closest ? e.closest('#page .blk') : null;
}

// --------------------------------------------------- reading the DOM
function readInl(node, out = []) {
  const push = n => {
    const last = out[out.length - 1];
    if (n.t === 'text' && last && last.t === 'text') last.v += n.v; else out.push(n);
  };
  for (const c of node.childNodes) {
    if (c.nodeType === 3) { if (c.data) push({ t: 'text', v: c.data }); continue; }
    if (c.nodeType !== 1) continue;
    if (c.classList.contains('caretmark')) { out.push({ t: 'caret' }); continue; }
    if (c.classList.contains('pgx') || c.classList.contains('noread')) continue; // editor decoration, not text
    if (c.classList.contains('parmark')) { out.push({ t: 'par' }); continue; }
    if (c.classList.contains('atom')) { out.push({ t: 'atom', src: c.dataset.src }); continue; }
    if (c.classList.contains('macro')) {
      const meta = JSON.parse(c.dataset.meta);
      const args = meta.args.map((a, k) => {
        if (!a.text) return { opt: !!a.opt, raw: a.raw };
        const ai = a.ai ?? k;
        const s = [...c.querySelectorAll(`.marg[data-ai="${ai}"]`)].find(x => x.closest('.macro') === c);
        return { opt: false, c: s ? readInl(s, []) : [] };
      });
      out.push({ t: 'macro', name: meta.name, args });
      continue;
    }
    if (c.tagName === 'BR') continue;
    let cmd = c.dataset.cmd;
    if (!cmd) cmd = { B: 'textbf', STRONG: 'textbf', I: 'emph', EM: 'emph', U: 'underline', SUP: 'textsuperscript', SUB: 'textsubscript' }[c.tagName];
    if (cmd) {
      const inner = readInl(c, []);
      if (inner.some(x => x.t !== 'caret')) out.push({ t: 'fmt', cmd, c: inner });
      else out.push(...inner);
      continue;
    }
    if (c.classList.contains('grp')) { out.push({ t: 'group', c: readInl(c, []) }); continue; }
    if (c.tagName === 'DIV' || c.tagName === 'P') { if (out.length) push({ t: 'par' }); }
    readInl(c, out);
  }
  return out;
}
function readBlock(blk, withCaret) {
  let mark = null, off = null;
  if (withCaret) {
    const sel = getSelection();
    if (sel.rangeCount && blk.contains(sel.getRangeAt(0).startContainer)) {
      off = getFlat(blk);
      const r = sel.getRangeAt(0).cloneRange();
      r.collapse(true);
      mark = el('span', 'caretmark');
      r.insertNode(mark);
    }
  }
  const inl = readInl(blk, []);
  if (mark) {
    const p = mark.parentNode; mark.remove(); p.normalize();
    if (off != null) setFlat(blk, off);
  }
  return inl;
}

// ------------------------------------------------------------ sending
function applyState(r) {
  if (r.blocks) S.blocks = r.blocks;
  setDirty(r.dirty);
  $('#b-undo').disabled = !r.can_undo;
  $('#b-redo').disabled = !r.can_redo;
  hooks.state.forEach(f => f(r));
}
function setDirty(d) {
  $('#dirty').classList.toggle('on', !!d);
  if (d) S.dirtyFiles.add(S.path); else S.dirtyFiles.delete(S.path);
  const f = $(`#tree .f[data-path="${CSS.escape(S.path || '')}"]`);
  if (f) f.classList.toggle('dirty', !!d);
  $('#status').textContent = d ? 'Unsaved' : 'Saved';
}

function markDirty(blk) {
  const id = blk.dataset.id;
  S.ver++;
  if (S.dirtyId != null && S.dirtyId !== id) commitDirty(false);
  S.dirtyId = id;
  clearTimeout(S.timer);
  S.timer = setTimeout(() => commitDirty(false), 650);
  $('#dirty').classList.add('on');
}

function withBusy(fn) {
  return enqueue(async () => {
    S.busy = true;
    try { await fn(); } finally {
      S.busy = false;
      if (S.buffer) {
        const t = S.buffer; S.buffer = '';
        document.execCommand('insertText', false, t);
      }
    }
  });
}

// Commits the dirty block. structural => re-renders and places the caret.
function commitDirty(structural) {
  clearTimeout(S.timer);
  const id = S.dirtyId;
  S.dirtyId = null;
  if (id == null) return chain;
  const blk = $(`#page [data-id="${id}"]`);
  if (!blk) return chain;
  if (blk.dataset.phantom) return commitPhantom(blk);
  const inl = readBlock(blk, structural);
  const ver = S.ver;
  const send = async () => {
    const r = await api('edit', { path: S.path, id: +id, inl, structural });
    applyState(r);
    if (structural || r.changed) renderDoc(r.focus);
    else {
      if (!r.same && ver === S.ver) replaceBlock(+id);
      renderSource();
    }
  };
  return structural ? withBusy(send) : enqueue(send);
}

function structuralEdit(blk) {
  S.dirtyId = blk.dataset.id;
  return commitDirty(true);
}

function commitPhantom(blk) {
  const inl = readBlock(blk, true);
  return withBusy(async () => {
    const r = await api('insert', { path: S.path, id: +blk.dataset.anchor, where: blk.dataset.where, inl });
    applyState(r);
    renderDoc(r.focus);
  });
}

function makePhantom(anchor, where) {
  const isItem = anchor.classList.contains('item');
  const p = el(isItem ? 'div' : 'p', 'blk phantom ' + (isItem ? 'item' : 'para'));
  p.contentEditable = 'true';
  p.dataset.phantom = '1';
  p.dataset.anchor = anchor.dataset.id;
  p.dataset.where = where;
  p.dataset.id = 'ph' + Date.now();
  if (isItem) p.dataset.marker = anchor.dataset.marker && /^[•–]$/.test(anchor.dataset.marker) ? anchor.dataset.marker : '…';
  if (where === 'after') anchor.after(p); else anchor.before(p);
  setFlat(p, 0);
}

function op(name, body, then) {
  return withBusy(async () => {
    const r = await api(name, { path: S.path, ...body });
    applyState(r);
    renderDoc(r.focus);
    hooks.op.forEach(f => f(r));
    if (then) then(r);
  });
}

// Enter on an empty line: \vspace{N\baselineskip} in its place
function phantomToSpace(ph) {
  const id = +ph.dataset.anchor, where = ph.dataset.where;
  const anchor = $(`#page [data-id="${id}"]`);
  ph.remove();
  const b = S.blocks[id];
  if (!anchor || !b) return;
  const after = r => {
    const sp = r.focus && $(`#page .vsp[data-id="${r.focus.id}"]`);
    if (sp) makePhantom(sp, 'after');
  };
  if (anchor.classList.contains('vsp')) {
    setSpacer(anchor, +anchor.dataset.lines + 1, after);
    return;
  }
  const sib = where === 'after' ? anchor.nextElementSibling : anchor.previousElementSibling;
  const cur = sib && sib.classList.contains('vsp') ? +sib.dataset.lines : 0;
  op('vspace', { s: b.start, e: b.end, side: where, lines: cur + 1 }, after);
}

function setSpacer(sp, lines, then) {
  const b = S.blocks[+sp.dataset.id];
  if (!b) return;
  lines = Math.round(lines * 4) / 4;
  if (Math.abs(lines) < 0.01) return op('delunit', { s: b.start, e: b.end }, then);
  const v = Math.round(lines * 100) / 100;
  return op('replace', { s: b.start, e: b.end, text: `\\vspace{${v === 1 ? '' : v}\\baselineskip}` }, then);
}

// ------------------------------------------------------- keyboard etc.
function hoistedRange(blk) {
  const sel = getSelection();
  let r = sel.getRangeAt(0).cloneRange();
  r.collapse(true);
  let e = r.startContainer.nodeType === 3 ? r.startContainer.parentElement : r.startContainer;
  while (e && e !== blk && blk.contains(e) && !e.classList.contains('marg')) {
    const pre = document.createRange();
    pre.selectNodeContents(e);
    pre.setEnd(r.startContainer, r.startOffset);
    const before = pre.toString().length;
    const total = e.textContent.length;
    const nr = document.createRange();
    if (before === total) nr.setStartAfter(e);
    else if (before === 0) nr.setStartBefore(e);
    else break;
    nr.collapse(true);
    r = nr;
    e = e.parentElement;
  }
  return r;
}

// Places the caret right after the (first) paragraph break in the model.
function insertCaretAfterPar(nodes) {
  for (let i = 0; i < nodes.length; i++) {
    const n = nodes[i];
    if (n.t === 'par') { nodes.splice(i + 1, 0, { t: 'caret' }); return true; }
    if (n.c && insertCaretAfterPar(n.c)) return true;
  }
  return false;
}

function navBlocks() { return [...document.querySelectorAll('#page .blk[contenteditable="true"]')]; }

function moveTo(blk, dir, x) {
  const list = navBlocks();
  const i = list.indexOf(blk);
  const t = list[i + dir];
  if (!t) return false;
  if (x != null) {
    const rc = t.getBoundingClientRect();
    const y = dir > 0 ? rc.top + 8 : rc.bottom - 8;
    t.scrollIntoView({ block: 'nearest' });
    const rc2 = t.getBoundingClientRect();
    const yy = dir > 0 ? rc2.top + 8 : rc2.bottom - 8;
    const pos = document.caretRangeFromPoint(Math.min(Math.max(x, rc2.left + 1), rc2.right - 1), yy);
    if (pos && t.contains(pos.startContainer)) {
      const host = (pos.startContainer.nodeType === 3 ? pos.startContainer.parentElement : pos.startContainer).closest('[contenteditable="true"]') || t;
      host.focus({ preventScroll: true });
      const s = getSelection(); s.removeAllRanges(); s.addRange(pos);
      return true;
    }
    void y;
  }
  setFlat(t, dir > 0 ? 0 : flatLen(t));
  return true;
}

function caretRect() {
  const s = getSelection();
  if (!s.rangeCount) return null;
  const r = s.getRangeAt(0).cloneRange();
  r.collapse(true);
  let rect = r.getClientRects()[0];
  if (!rect) {
    const m = el('span', '', '​');
    r.insertNode(m);
    rect = m.getBoundingClientRect();
    const p = m.parentNode; m.remove(); p.normalize();
  }
  return rect;
}

function onKeyDown(e) {
  const mod = e.ctrlKey || e.metaKey;
  if (mod && e.key.toLowerCase() === 's') { e.preventDefault(); if (e.shiftKey) saveAs(); else save(); return; }
  if (mod && !e.shiftKey && e.key.toLowerCase() === 'z') { e.preventDefault(); undo('undo'); return; }
  if (mod && (e.key.toLowerCase() === 'y' || (e.shiftKey && e.key.toLowerCase() === 'z'))) { e.preventDefault(); undo('redo'); return; }
  if (!$('#modal').hidden) return;
  if (e.target.closest && e.target.closest('.targ')) { if (e.key === 'Enter') { e.preventDefault(); e.target.blur(); } return; }
  const blk = e.target.closest && e.target.closest('#page .blk');
  if (!blk) return;
  if (mod && e.key.toLowerCase() === 'a') {
    // 1st Ctrl+A: the paragraph; 2nd: the whole document (for copying)
    e.preventDefault();
    const sel = getSelection();
    const host = e.target.closest('[contenteditable="true"]') || blk;
    const whole = sel.rangeCount && sel.toString().length >= host.textContent.length - 1 && host.textContent.length > 0;
    if (whole) selectWholeDoc();
    else { const r = document.createRange(); r.selectNodeContents(host); sel.removeAllRanges(); sel.addRange(r); }
    return;
  }
  // selection across several blocks: copy only (typing or deleting would corrupt the text)
  if (spansBlocks() && (e.key.length === 1 || e.key === 'Backspace' || e.key === 'Delete' || e.key === 'Enter') && !mod) {
    e.preventDefault();
    toast('The selection spans several blocks: you can copy it (Ctrl+C). To remove blocks, use Delete on the bar.');
    return;
  }
  if (S.busy) { if (!['Shift', 'Control', 'Alt', 'Meta'].includes(e.key) && e.key.length !== 1) e.preventDefault(); return; }
  if (mod && ['b', 'i', 'u'].includes(e.key.toLowerCase())) { e.preventDefault(); format({ b: 'bold', i: 'italic', u: 'underline' }[e.key.toLowerCase()]); return; }
  if (mod && (e.key === '=' || e.key === '+')) { e.preventDefault(); format(e.shiftKey ? 'superscript' : 'subscript'); return; }
  if (mod && e.key.toLowerCase() === 'm') { e.preventDefault(); insertMath(); return; }
  const sel = getSelection();
  const collapsed = sel.rangeCount && sel.getRangeAt(0).collapsed;
  if (e.key === 'Enter') {
    e.preventDefault();
    if (blk.dataset.phantom) {
      // empty lines don't exist in LaTeX: Enter on one becomes real vertical space
      if (!blk.textContent.trim()) phantomToSpace(blk);
      return;
    }
    if (e.shiftKey) { insertAtom('\\\\\n', 'br'); return; }
    if (blk.closest('.macro')) return;
    const off = getFlat(blk), len = flatLen(blk);
    if (blk.classList.contains('heading') || off >= len) { flushThen(() => makePhantom(blk, 'after')); return; }
    if (off === 0) { flushThen(() => makePhantom(blk, 'before')); return; }
    const r = hoistedRange(blk);
    const pm = el('span', 'parmark');
    r.insertNode(pm);
    const after = document.createRange();
    after.setStartAfter(pm); after.collapse(true);
    sel.removeAllRanges(); sel.addRange(after);
    S.dirtyId = blk.dataset.id;
    clearTimeout(S.timer);
    const inl = readInl(blk, []).map(n => n);
    insertCaretAfterPar(inl);
    S.dirtyId = null;
    withBusy(async () => {
      const res = await api('edit', { path: S.path, id: +blk.dataset.id, inl, structural: true });
      applyState(res); renderDoc(res.focus);
    });
    return;
  }
  if (e.key === 'Backspace' && collapsed && getFlat(blk) === 0 && !e.target.closest('.marg')) {
    e.preventDefault();
    if (blk.dataset.phantom) { const prev = navBlocks()[navBlocks().indexOf(blk) - 1]; blk.remove(); if (prev) setFlat(prev, flatLen(prev)); return; }
    commitDirty(false);
    op('merge', { id: +blk.dataset.id });
    return;
  }
  if (e.key === 'Delete' && collapsed && getFlat(blk) >= flatLen(blk) && !e.target.closest('.marg')) {
    const next = navBlocks()[navBlocks().indexOf(blk) + 1];
    if (next && !next.dataset.phantom) {
      e.preventDefault();
      commitDirty(false);
      op('merge', { id: +next.dataset.id });
    }
    return;
  }
  if (!collapsed || e.shiftKey || mod) return;
  if (e.key === 'ArrowLeft' && getFlat(blk) === 0) { if (moveTo(blk, -1)) e.preventDefault(); return; }
  if (e.key === 'ArrowRight' && getFlat(blk) >= flatLen(blk)) { if (moveTo(blk, 1)) e.preventDefault(); return; }
  if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
    const rc = caretRect(); const br = blk.getBoundingClientRect();
    if (!rc) return;
    const lh = parseFloat(getComputedStyle(blk).lineHeight) || 24;
    if (e.key === 'ArrowUp' && rc.top - br.top < lh * 0.8) { if (moveTo(blk, -1, rc.left)) e.preventDefault(); }
    if (e.key === 'ArrowDown' && br.bottom - rc.bottom < lh * 0.8) { if (moveTo(blk, 1, rc.left)) e.preventDefault(); }
  }
}

function selectWholeDoc() {
  const page = $('#page');
  const r = document.createRange();
  r.selectNodeContents(page);
  const sel = getSelection();
  sel.removeAllRanges();
  sel.addRange(r);
}
function spansBlocks() {
  const sel = getSelection();
  if (!sel.rangeCount || sel.isCollapsed) return false;
  const r = sel.getRangeAt(0);
  const at = n => (n.nodeType === 3 ? n.parentElement : n).closest('#page .blk');
  const a = at(r.startContainer), b = at(r.endContainer);
  return !a || a !== b;
}

function flushThen(fn) {
  commitDirty(false);
  // fn may enqueue another operation: don't wait for it (or the queue deadlocks)
  enqueue(async () => { fn(); });
}

function onBeforeInput(e) {
  if (!e.target.closest || !e.target.closest('#page') || e.target.closest('.targ')) return;
  if (spansBlocks()) { e.preventDefault(); return; }
  if (S.busy) {
    e.preventDefault();
    if (e.inputType === 'insertText' && e.data) S.buffer += e.data;
    return;
  }
  if (e.inputType === 'insertParagraph' || e.inputType === 'insertLineBreak') { e.preventDefault(); return; }
  if (e.inputType === 'insertText' && e.data === '"') {
    e.preventDefault();
    const s = getSelection(); const r = s.getRangeAt(0);
    let prev = '';
    if (r.startContainer.nodeType === 3 && r.startOffset > 0) prev = r.startContainer.data[r.startOffset - 1];
    document.execCommand('insertText', false, !prev || /[\s(\[ —–]/.test(prev) ? '“' : '”');
  }
}

function onInput(e) {
  const blk = e.target.closest && e.target.closest('#page .blk');
  if (!blk) return;
  if (blk.dataset.phantom) {
    clearTimeout(S.timer);
    S.dirtyId = blk.dataset.id;
    S.timer = setTimeout(() => commitDirty(false), 500);
    return;
  }
  markDirty(blk);
}

function onPaste(e) {
  const blk = e.target.closest && e.target.closest('#page .blk');
  if (!blk) return;
  e.preventDefault();
  if (spansBlocks()) { toast('The selection spans several blocks: paste inside a single paragraph.'); return; }
  const text = (e.clipboardData.getData('text/plain') || '').replace(/\r\n/g, '\n');
  const parts = text.split(/\n\s*\n/).map(p => p.replace(/\s*\n\s*/g, ' '));
  if (parts.length === 1 || blk.dataset.phantom || blk.closest('.macro') || blk.classList.contains('heading')) {
    document.execCommand('insertText', false, parts.join(' '));
    return;
  }
  const sel = getSelection();
  const r = sel.getRangeAt(0);
  r.deleteContents();
  const frag = document.createDocumentFragment();
  parts.forEach((p, k) => {
    if (k) frag.append(el('span', 'parmark'));
    frag.append(document.createTextNode(p));
  });
  const caret = el('span', 'caretmark');
  frag.append(caret);
  r.insertNode(frag);
  S.dirtyId = blk.dataset.id;
  clearTimeout(S.timer);
  const inl = readInl(blk, []);
  withBusy(async () => {
    const res = await api('edit', { path: S.path, id: +blk.dataset.id, inl, structural: true });
    applyState(res); renderDoc(res.focus);
  });
  S.dirtyId = null;
}

function format(cmd) {
  const blk = curBlock();
  if (!blk || blk.classList.contains('locked')) return;
  document.execCommand(cmd);
  if (blk.dataset.phantom) return;
  structuralEdit(blk);
}

// --------------------------------------------------------- atoms/modal
function modal({ title, src, preview, del, onOk, onDel, onClose, readOnlyHtml, form, okText }) {
  const m = $('#modal'), ta = $('#m-src'), pv = $('#m-prev');
  $('#m-title').textContent = title;
  $('#m-del').hidden = !del;
  ta.hidden = !!(readOnlyHtml || form);
  $('#m-ok').hidden = !!readOnlyHtml;
  $('#m-ok').textContent = okText || 'Apply';
  pv.innerHTML = '';
  if (readOnlyHtml || form) { pv.append(readOnlyHtml || form); pv.style.maxHeight = '64vh'; } else pv.style.maxHeight = '';
  if (form) preview = null;
  ta.value = src || '';
  const paint = () => {
    if (readOnlyHtml || form) return;
    if (!preview) { pv.innerHTML = ''; return; }
    pv.innerHTML = '';
    const d = el('div');
    preview(ta.value, d);
    pv.append(d);
  };
  ta.oninput = paint;
  paint();
  m.hidden = false;
  if (form) { const f = form.querySelector("input[type=text]"); if (f) { f.focus(); f.select(); } } else if (!readOnlyHtml) { ta.focus(); }
  const close = () => { m.hidden = true; if (onClose) onClose(); ta.oninput = null; document.removeEventListener('keydown', key, true); };
  const ok = () => { close(); onOk && onOk(ta.value); };
  const key = ev => {
    if (ev.key === 'Escape') { ev.preventDefault(); close(); }
    if (ev.key === 'Enter' && (ev.ctrlKey || ev.metaKey)) { ev.preventDefault(); if (!readOnlyHtml) ok(); }
  };
  document.addEventListener('keydown', key, true);
  $('#m-ok').onclick = ok;
  $('#m-cancel').onclick = close;
  $('#m-del').onclick = () => { close(); onDel && onDel(); };
}

// ---- formulas: a visual editor (MathLive), no code to type
let mathReady = null;
function mathlive() {
  mathReady = mathReady || new Promise((ok, no) => {
    const base = 'https://cdn.jsdelivr.net/npm/mathlive@0.105.3/';
    const sc = el('script');
    sc.src = base + 'mathlive.min.js';
    sc.onload = () => { MathfieldElement.fontsDirectory = base + 'fonts'; MathfieldElement.soundsDirectory = null; ok(); };
    sc.onerror = () => { mathReady = null; no(new Error('The formula editor failed to load (no internet?)')); };
    document.head.append(sc);
  });
  return mathReady;
}
// splits "$x$", "\\[x\\]", "\\ce{x}", "\\begin{equation}x\\end{equation}" into [open, x, close]
function mathParts(src) {
  const t = src.trim();
  const m = t.match(/^(\$\$|\$|\\\[|\\\()([\s\S]*?)(\$\$|\$|\\\]|\\\))$/) || t.match(/^(\\begin\{(?:equation|displaymath)\*?\}(?:\s*\\label\{[^}]*\})?)([\s\S]*?)((?:\\label\{[^}]*\}\s*)?\\end\{(?:equation|displaymath)\*?\})$/);
  if (m) return [m[1], m[2], m[3]];
  return /^\\ce\s*\{/.test(t) ? ['', t, ''] : null;
}
async function editMath({ src, title, onOk, onDel, toSource }) {
  const parts = mathParts(src);
  try { await mathlive(); } catch (e) { toast(e.message, true); return; }
  const f = el('div', 'mathform');
  const mf = document.createElement('math-field');
  mf.mathVirtualKeyboardPolicy = 'manual';
  const inner = parts ? parts[1].trim() : '';
  f.append(mf);
  // it only works once it is on the page: open the dialog, then load the formula
  let before = null;
  const hide = () => window.mathVirtualKeyboard.hide();
  modal({
    title, form: f, del: !!onDel, onClose: hide,
    onOk: () => { if (mf.value !== before || !inner) onOk(mf.value.trim() ? parts[0] + mf.value + parts[2] : ''); },
    onDel,
  });
  if (parts) {
    mf.macros = { ...mf.macros, ...Object.fromEntries(Object.entries(mathMacros()).filter(([k]) => inner.includes(k)).map(([k, v]) => [k.slice(1), v])) };
    mf.value = inner;
  }
  // something it doesn't know (siunitx, alignments): it would come back changed
  if (!parts || mf.errors.length || /\\(SI|si|qty|unit|num|ang|SIrange|label|tag|intertext)(?![a-zA-Z])/.test(inner)) { $('#m-cancel').click(); toSource(); return; }
  const kb = el('button', 'tb wide', '⌨ Symbols');
  kb.type = 'button';
  kb.onclick = () => { const k = window.mathVirtualKeyboard; if (k.visible) k.hide(); else k.show(); mf.focus(); };
  f.append(kb);
  before = mf.value;
  setTimeout(() => mf.focus(), 50);
}

function editAtom(a) {
  const blk = a.closest('.blk');
  if (!blk) return;
  const kind = a.dataset.kind, src = a.dataset.src;
  const toSource = () => openSource(+blk.dataset.id, src);
  if (!['math', 'dmath', 'ce'].includes(kind)) { toSource(); return; }
  const live = () => (a.isConnected ? a : [...document.querySelectorAll('#page .atom')].find(x => x.dataset.src === src));
  editMath({
    src, title: kind === 'ce' ? 'Chemical formula' : 'Formula', toSource,
    onOk: v => {
      const n = live(); if (!n) return;
      const at = n.closest('.blk');
      if (!v) n.remove(); else { n.dataset.src = v; paintAtom(n); }
      structuralEdit(at);
    },
    onDel: () => { const n = live(); if (!n) return; const at = n.closest('.blk'); n.remove(); structuralEdit(at); },
  });
}

function editRaw(id) {
  commitDirty(false);
  const b = S.blocks[id];
  if (!b) return;
  const toSource = () => openSource(id);
  if (b.kind !== 'math') { toSource(); return; }
  editMath({ src: b.src, title: 'Formula', toSource, onOk: v => op('raw', { id, src: v }), onDel: () => op('raw', { id, src: '' }) });
}

let savedRange = null;
function insertAtom(src, kind) {
  const blk = curBlock();
  if (!blk || blk.dataset.phantom) return;
  const a = renderAtom({ src, kind });
  const r = getSelection().getRangeAt(0);
  r.deleteContents();
  r.insertNode(a);
  r.setStartAfter(a); r.collapse(true);
  structuralEdit(blk);
}
function insertMath() {
  const blk = curBlock();
  if (!blk || blk.dataset.phantom || blk.classList.contains('locked')) { toast('Place the cursor in a paragraph first.'); return; }
  const sel = getSelection();
  savedRange = sel.rangeCount ? sel.getRangeAt(0).cloneRange() : null;
  const selected = savedRange ? savedRange.toString() : '';
  editMath({
    title: 'Insert formula', src: `$${selected}$`, toSource: () => toast('This selection cannot become a formula.'),
    onOk: v => {
      if (!v) return;
      const s = getSelection(); s.removeAllRanges(); if (savedRange) s.addRange(savedRange);
      insertAtom(v, 'math');
    },
  });
}

// The toolbar may take a second line when a block is selected and push the text
// down between press and release: what counts is where the button was pressed.
let pressed = null;
document.addEventListener('mousedown', e => { pressed = { t: e.target, x: e.clientX, y: e.clientY }; }, true);

function onClick(e) {
  const same = pressed && pressed.t.isConnected && Math.hypot(e.clientX - pressed.x, e.clientY - pressed.y) < 4 && pressed.t.closest && pressed.t.closest('#page');
  const t = same ? pressed.t : e.target;
  if (!t.closest) return;
  const note = t.closest('#page .fnote');
  document.querySelectorAll('#page .fnote.open').forEach(x => { if (x !== note) x.classList.remove('open'); });
  if (note && !t.closest('.marg')) { note.classList.toggle('open'); const m = note.querySelector('.marg'); if (note.classList.contains('open') && m) m.focus(); return; }
  if (t.closest('.targ')) return;
  const atom = t.closest('#page .atom');
  if (atom && !atom.closest('.raw')) {
    e.preventDefault();
    // a formula opens on click; other commands go to the Source panel on double click
    if (/^k-(math|dmath|ce)$/.test('k-' + atom.dataset.kind) || e.detail >= 2) editAtom(atom);
    return;
  }
  // boxes, tables, commands and spaces: one click selects, a double click edits
  const h = t.closest('#page .env-h, #page .raw, #page .cmd, #page .vsp');
  if (h && !t.closest('button')) { if (e.detail >= 2) editRaw(+h.dataset.id); return; }
  const raw = t.closest('#page .comment, #page .blk.locked');
  if (raw) { if (e.detail >= 2) editRaw(+raw.dataset.id); return; }
}

function onFocusIn(e) {
  const blk = e.target.closest && e.target.closest('#page .blk');
  if (!blk || blk.dataset.phantom) return;
  if (S.lastId !== blk.dataset.id) {
    if (S.dirtyId != null && S.dirtyId !== blk.dataset.id) commitDirty(false);
    S.lastId = blk.dataset.id;
    syncStyleSelect();
    renderSource();
  }
}

function syncStyleSelect() {
  const b = S.blocks[S.lastId];
  const s = $('#style');
  s.disabled = !b || b.kind === 'item';
  if (!b) return;
  s.value = b.kind === 'heading' ? b.env : 'para';
}

// ------------------------------------------------------------- source
function renderSource() {
  if (!S.showSource || S.srcEditing) return;
  const v = $('#src-view');
  let before = '', cur = '', after = '';
  const id = S.lastId != null ? +S.lastId : -1;
  for (const b of S.blocks) {
    if (b.id < id) before += b.src; else if (b.id === id) cur = b.src; else after += b.src;
  }
  v.innerHTML = esc(before) + '<mark>' + esc(cur) + '</mark>' + esc(after);
  const m = $('mark', v);
  if (m && cur) {
    const vr = v.getBoundingClientRect(), mr = m.getBoundingClientRect();
    if (mr.top < vr.top || mr.bottom > vr.bottom) v.scrollTop += mr.top - vr.top - vr.height / 3;
  }
}

function showSource(on) {
  S.showSource = on;
  $('#source').hidden = !on;
  $('#b-source').classList.toggle('on', on);
  renderSource();
}
// the source in edit mode, with a passage of block `id` selected
async function editSource(id, needle) {
  await commitDirty(false); await chain;
  S.srcEditing = true;
  const ta = $('#src-edit');
  const all = S.blocks.map(b => b.src).join('');
  $('#src-view').hidden = true; ta.hidden = false;
  $('#b-src-edit').hidden = true; $('#b-src-apply').hidden = false; $('#b-src-cancel').hidden = false;
  const b = id != null && S.blocks[+id];
  let at = 0, len = 0;
  if (b) {
    // (b.start is in bytes; the textarea counts characters)
    at = S.blocks.slice(0, b.id).reduce((n, x) => n + x.src.length, 0);
    const k = needle ? b.src.indexOf(needle) : -1;
    len = k >= 0 ? needle.length : b.src.trimEnd().length;
    if (k >= 0) at += k;
  }
  ta.value = all.slice(0, at); // the height up to there is where to scroll
  const top = ta.scrollHeight;
  ta.value = all;
  ta.focus();
  ta.setSelectionRange(at, at + len);
  ta.scrollTop = b ? top - ta.clientHeight / 2 : 0;
}
function openSource(id, needle) { showSource(true); editSource(id, needle); }

// ------------------------------------------------------------ files
function renderTree() {
  const q = $('#filter').value.trim().toLowerCase();
  const tree = $('#tree');
  tree.textContent = '';
  const item = (f, label, sub) => {
    const e = el('div', 'f', label);
    if (sub) e.append(el('span', 'fp', sub));
    e.dataset.path = f;
    e.title = f;
    if (f === S.path) e.classList.add('cur');
    if (S.dirtyFiles.has(f)) e.classList.add('dirty');
    e.onclick = () => openFile(f);
    tree.append(e);
  };
  // a book lists its files in book order, grouped by part
  if (S.entries) {
    let lastGroup = null;
    for (const x of S.entries) {
      if (q && !(x.title + ' ' + x.path + ' ' + x.group).toLowerCase().includes(q)) continue;
      if (x.group !== lastGroup) { tree.append(el('div', 'dir', x.group || 'Início')); lastGroup = x.group; }
      item(x.path, x.title, x.path.split('/').pop().replace(/\.tex$/, ''));
    }
    return;
  }
  let lastDir = null;
  for (const f of S.files) {
    if (q && !f.toLowerCase().includes(q)) continue;
    const i = f.lastIndexOf('/');
    const dir = i >= 0 ? f.slice(0, i) : '';
    if (dir !== lastDir) { tree.append(el('div', 'dir', dir || '/')); lastDir = dir; }
    item(f, f.slice(i + 1));
  }
}

function applyListing(r) {
  S.files = r.files || [];
  S.entries = r.entries || null;
}

// Books of the folder (tex-editor/*.json): the side bar shows only the open
// book's files. Without books, every .tex of the folder.
function setupBooks(names, cur) {
  const s = $('#book');
  s.textContent = '';
  if (!names || !names.length) { s.hidden = true; return; }
  for (const n of names) { const o = el('option', '', n); o.value = n; s.append(o); }
  s.value = cur || names[0];
  s.hidden = false;
  s.onchange = async () => {
    try {
      await commitDirty(false);
      const r = await api('setbook', { book: s.value });
      applyListing(r);
      renderTree();
      if (S.files.length && !S.files.includes(S.path)) openFile(S.files[0]);
      else if (S.path) openFile(S.path);
    } catch (e) { toast(e.message, true); }
  };
}

let openSeq = 0;
async function openFile(path, reload) {
  const seq = ++openSeq;
  await commitDirty(false);
  await chain;
  try {
    const r = await api(reload ? 'reload' : 'open', { path });
    if (seq !== openSeq) return;
    showDoc(r);
    if (r.locked) toast(`${r.locked} passage(s) could not be parsed and were kept as code only (in light red).`);
  } catch (e) { toast(e.message, true); }
}

async function save(force) {
  if (!S.path) return;
  await commitDirty(false);
  await chain;
  try {
    // saves every changed file (a layout change may touch the preamble too)
    const r = await api('saveall', { path: S.path, force: !!force });
    applyState(r);
    for (const f of r.saved) S.dirtyFiles.delete(f);
    renderTree();
    if (r.errors.length) toast(r.errors.join(' · '), true);
    else if (r.conflicts.length) {
      if (confirm(`These files were changed outside the editor: ${r.conflicts.join(', ')}.\n\nOverwrite anyway? (The version on disk goes to the backup.)`)) save(true);
    } else toast(r.saved.length ? 'Saved: ' + r.saved.join(', ') : 'Nothing to save.');
    $('#banner').hidden = true;
  } catch (e) { toast(e.message, true); }
}

async function refreshDirtyFiles() {
  try {
    const r = await api('files', {});
    S.dirtyFiles = new Set(r.dirty);
    renderTree();
  } catch (_) { /* ignore */ }
}

function showDoc(r) {
  S.path = r.path; S.styles = r.styles || {}; S.lastId = null;
  if (r.macros) S.macros = r.macros;
  hooks.open.forEach(f => f(r));
  applyState(r);
  $('#fname').textContent = r.path;
  document.title = r.path.split('/').pop() + ' — TeX Editor';
  $('#banner').hidden = true;
  renderTree();
  renderDoc(null);
  $('#doc').scrollTop = 0;
  try { localStorage.setItem('tex-editor:last', r.path); } catch (_) { /* no storage */ }
}

async function saveAs() {
  if (!S.path) return;
  await commitDirty(false);
  await chain;
  const inputs = S.blocks.filter(b => b.kind === 'cmd' && (b.env === 'input' || b.env === 'include'));
  const isMain = S.blocks.some(b => b.kind === 'cmd' && b.env === 'documentclass');
  const stem = S.path.replace(/\.tex$/, '');
  const f = el('div', 'saveas');
  const opt = (value, title, desc) => {
    const l = el('label', 'sa-opt');
    const r = el('input'); r.type = 'radio'; r.name = 'sa-mode'; r.value = value;
    const t = el('div'); t.append(el('b', '', title), el('div', 'sa-desc', desc));
    l.append(r, t);
    return l;
  };
  f.append(opt('copy', 'Copy of this file',
    'Saves the file as it is now, with the \\input lines intact: they keep pointing to the same files. The editor switches to the copy; the original stays as it was on disk.'));
  f.append(opt('flat', 'Complete .tex file',
    'Replaces each \\input and \\include with the contents of the file, recursively, and saves everything into a single .tex. Unsaved passages go in as they are in the editor. The current file stays open.'));
  const info = el('div', 'sa-info');
  const paint = () => {
    info.textContent = '';
    const mode = f.querySelector('input[name=sa-mode]:checked').value;
    if (mode === 'flat') {
      if (!inputs.length) info.append(el('div', 'warn', 'This file has no \\input or \\include: the result will be the same as a copy.'));
      else info.append(el('div', '', `${inputs.length} file(s) included directly: ` + inputs.map(b => (b.target || b.src.trim())).join(', ') + ' (plus whatever they include).'));
      if (!isMain) info.append(el('div', 'warn', 'This file has no \\documentclass. For a .tex that compiles on its own, open the main file (e.g. main.tex or wrapper_capXX.tex) and use this option there.'));
    } else if (inputs.length) {
      info.append(el('div', '', 'The \\input lines use relative paths. If you save to another folder, LaTeX may not find the included files.'));
    }
    info.append(el('div', 'muted', 'Images (\\includegraphics, \\imagem) are not copied: the new file works in the same folder as the original.'));
  };
  const name = el('input'); name.type = 'text'; name.spellcheck = false; name.className = 'sa-name';
  const setName = () => {
    const mode = f.querySelector('input[name=sa-mode]:checked').value;
    name.value = mode === 'flat' ? `${stem}-full.tex` : `${stem}-copy.tex`;
  };
  f.querySelectorAll('input[name=sa-mode]').forEach(r => r.onchange = () => { setName(); paint(); });
  const first = f.querySelector(`input[value=${isMain && inputs.length ? 'flat' : 'copy'}]`);
  first.checked = true;
  const nl = el('label', 'sa-label', 'File path, relative to the open folder:');
  f.append(nl, name, info);
  setName(); paint();
  name.onkeydown = e => { if (e.key === 'Enter') { e.preventDefault(); $('#m-ok').click(); } };
  const run = async (to, mode, overwrite) => {
    try {
      const r = await api('saveas', { path: S.path, to, mode, overwrite });
      if (r.files) applyListing(r);
      if (mode === 'flat') {
        renderTree();
        let msg = `Generated ${r.written} with ${r.inlined.length} included file(s).`;
        if (r.missing.length) { msg += ` Not found: ${r.missing.join(', ')}.`; toast(msg, true); } else toast(msg);
      } else {
        showDoc(r);
        toast('Saved as ' + r.path);
      }
    } catch (e) {
      if (e.status === 409 && confirm(e.message + '\n\nReplace?')) run(to, mode, true);
      else if (e.status !== 409) toast(e.message, true);
    }
  };
  modal({
    title: 'Save as',
    form: f,
    okText: 'Save',
    onOk: () => run(name.value.trim(), f.querySelector('input[name=sa-mode]:checked').value, false),
  });
}

async function undo(which) {
  await commitDirty(false);
  op(which, {});
}

async function showDiff() {
  await commitDirty(false);
  await chain;
  const r = await api('diff', { path: S.path });
  const box = el('div', 'diff');
  if (!r.diff.trim()) box.append(el('div', 'gap', 'No changes since the last save.'));
  for (const line of r.diff.split('\n')) {
    if (!line) continue;
    const c = line === '@@' ? 'gap' : line[5] === '+' ? 'add' : line[5] === '-' ? 'del' : '';
    box.append(el('div', c, line === '@@' ? '⋯' : line));
  }
  modal({ title: 'Changes (disk → editor)', readOnlyHtml: box });
}

let polling = false;
async function poll() {
  if (polling || !S.path || document.hidden) return;
  polling = true;
  try {
    const r = await api('check', { path: S.path });
    if (r.changed) {
      if (!r.dirty && S.dirtyId == null) { await openFile(S.path, true); toast('The file changed on disk and was reloaded.'); }
      else {
        const b = $('#banner');
        b.innerHTML = '';
        b.append(el('span', '', 'This file was changed outside the editor.'));
        const re = el('button', 'tb wide', 'Reload from disk (discards unsaved changes)');
        re.onclick = () => openFile(S.path, true);
        b.append(re);
        b.hidden = false;
      }
    }
  } catch (_) { /* server unreachable */ } finally { polling = false; }
}

// ------------------------------------------------------------- startup
async function init() {
  document.execCommand('styleWithCSS', false, false);
  const page = $('#page');
  page.addEventListener('keydown', onKeyDown);
  document.addEventListener('keydown', e => {
    if (e.target.closest && e.target.closest('#page')) return;
    const mod = e.ctrlKey || e.metaKey;
    if (!mod) return;
    const k = e.key.toLowerCase();
    if (k === 's') { e.preventDefault(); if (e.shiftKey) saveAs(); else save(); return; }
    if (k === 'a' && !/^(INPUT|TEXTAREA|SELECT)$/.test(e.target.tagName || '') && $('#modal').hidden) { e.preventDefault(); selectWholeDoc(); return; }
    const typing = /^(INPUT|TEXTAREA|SELECT)$/.test(e.target.tagName || '') || !$('#modal').hidden;
    if (typing) return;
    if (k === 'z' && !e.shiftKey) { e.preventDefault(); undo('undo'); }
    else if (k === 'y' || (k === 'z' && e.shiftKey)) { e.preventDefault(); undo('redo'); }
  });
  page.addEventListener('beforeinput', onBeforeInput);
  page.addEventListener('input', onInput);
  page.addEventListener('paste', onPaste);
  page.addEventListener('click', onClick);
  page.addEventListener('focusin', onFocusIn);
  page.addEventListener('focusout', e => {
    if (e.target.closest && e.target.closest('.targ')) { commitTitle(e.target.closest('.targ')); return; }
    const blk = e.target.closest && e.target.closest('#page .blk');
    if (blk && S.dirtyId === blk.dataset.id && !blk.contains(e.relatedTarget)) commitDirty(false);
  });
  document.querySelectorAll('.tb.fmt').forEach(b => b.addEventListener('mousedown', ev => { ev.preventDefault(); format(b.dataset.cmd); }));
  $('#b-math').addEventListener('mousedown', ev => { ev.preventDefault(); insertMath(); });
  $('#b-undo').onclick = () => undo('undo');
  $('#b-redo').onclick = () => undo('redo');
  $('#b-save').onclick = () => save();
  $('#b-saveas').onclick = () => saveAs();
  $('#b-diff').onclick = showDiff;
  $('#b-files').onclick = () => $('#files').classList.toggle('hide');
  $('#b-codes').onclick = () => { document.body.classList.toggle('codes'); $('#b-codes').classList.toggle('on'); };
  $('#b-source').onclick = () => showSource(!S.showSource);
  $('#b-src-edit').onclick = () => editSource(S.lastId);
  const endSrcEdit = () => {
    S.srcEditing = false;
    $('#src-view').hidden = false; $('#src-edit').hidden = true;
    $('#b-src-edit').hidden = false; $('#b-src-apply').hidden = true; $('#b-src-cancel').hidden = true;
    renderSource();
  };
  $('#b-src-apply').onclick = async () => {
    const src = $('#src-edit').value;
    endSrcEdit();
    op('setsource', { src });
  };
  $('#b-src-cancel').onclick = endSrcEdit;
  $('#style').onchange = async () => {
    const id = S.lastId;
    const to = $('#style').value;
    if (id == null) return;
    await commitDirty(false);
    op('retype', { id: +id, to });
  };
  $('#filter').oninput = renderTree;
  window.addEventListener('beforeunload', e => { if (S.dirtyFiles.size || S.dirtyId != null) { e.preventDefault(); e.returnValue = ''; } });
  setInterval(poll, 4000);
  window.addEventListener('focus', poll);

  // KaTeX comes from the CDN; wait a bit for it before the first render
  for (let i = 0; i < 40 && !window.katex; i++) await new Promise(r => setTimeout(r, 50));

  const r = await api('init');
  applyListing(r);
  setupBooks(r.books, r.book);
  let last = null;
  try { last = localStorage.getItem('tex-editor:last'); } catch (_) { /* no storage */ }
  const first = r.initial || (last && S.files.includes(last) ? last : null) || S.files[0];
  renderTree();
  if (first) openFile(first);
  else $('#page').append(el('div', 'empty-doc', 'No .tex files in this folder.'));
}

init().catch(e => toast(e.message, true));
