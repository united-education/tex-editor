'use strict';
// LaTeX -> what it prints. Draws the commands of the text and of the preamble
// (macros, titles, captions) so the page never has to show their code. Text
// arguments stay editable: they come in as "slots" the caller fills.
//
// texInto() returns { bad, visible, par, used }:
//   bad      something here can't be drawn in HTML (tikz, conditionals...)
//   visible  whether anything is printed at all
//   par      it opens its own paragraph
//   used     which slots were placed

const TV_SIZE = { tiny: 0.548, scriptsize: 0.73, footnotesize: 0.822, small: 0.913, normalsize: 1, large: 1.096, Large: 1.315, LARGE: 1.578, huge: 1.894, Huge: 2.272 };
const TV_DECL = {
  bfseries: { fontWeight: '700' }, mdseries: { fontWeight: '400' }, itshape: { fontStyle: 'italic' }, em: { fontStyle: 'italic' }, slshape: { fontStyle: 'italic' },
  upshape: { fontStyle: 'normal' }, scshape: { fontVariant: 'small-caps' }, normalfont: { fontWeight: '400', fontStyle: 'normal', fontVariant: 'normal' },
  sffamily: { fontFamily: 'var(--f-sans)' }, ttfamily: { fontFamily: 'var(--f-mono)' }, rmfamily: { fontFamily: 'var(--f-serif)' },
};
const TV_WRAP = {
  textbf: 'bfseries', textit: 'itshape', emph: 'em', textsl: 'slshape', textsc: 'scshape', textsf: 'sffamily', texttt: 'ttfamily',
  textup: 'upshape', textrm: 'rmfamily', textmd: 'mdseries', textnormal: 'normalfont',
};
const TV_SYM = {
  ldots: '…', dots: '…', textellipsis: '…', textbullet: '•', S: '§', P: '¶', textdegree: '°', copyright: '©', textcopyright: '©', textregistered: '®', texttrademark: '™',
  textasciitilde: '~', textbackslash: '\\', textasciicircum: '^', textunderscore: '_', textbar: '|', textless: '<', textgreater: '>', LaTeX: 'LaTeX', TeX: 'TeX',
  ss: 'ß', o: 'ø', O: 'Ø', ae: 'æ', AE: 'Æ', oe: 'œ', aa: 'å', l: 'ł', i: 'ı', textendash: '–', textemdash: '—', textquotedblleft: '“', textquotedblright: '”',
  textquoteleft: '‘', textquoteright: '’', guillemotleft: '«', guillemotright: '»', euro: '€', texteuro: '€', textmu: 'µ', checkmark: '✓', dag: '†', ddag: '‡',
  textordmasculine: 'º', textordfeminine: 'ª', texttimes: '×', textminus: '−', textperiodcentered: '·', textrightarrow: '→', textleftarrow: '←',
  quad: '\u2003', qquad: '\u2003\u2003', enspace: '\u2002', enskip: '\u2002', thinspace: '\u2009', space: ' ', nobreakspace: '\u00a0', slash: '/',
};
const TV_ACCENT = { "'": '\u0301', '`': '\u0300', '^': '\u0302', '"': '\u0308', '~': '\u0303', '=': '\u0304', '.': '\u0307' };
// commands that print nothing -> how many {arguments} to skip
const TV_SILENT = {
  noindent: 0, indent: 0, leavevmode: 0, selectfont: 0, relax: 0, protect: 0, strut: 0, null: 0, nobreak: 0, allowbreak: 0, nopagebreak: 0, pagebreak: 0, unskip: 0,
  ignorespaces: 0, ignorespacesafterend: 0, phantomsection: 0, FloatBarrier: 0, sloppy: 0, fussy: 0, raggedbottom: 0, flushbottom: 0, boldmath: 0, unboldmath: 0, nolinebreak: 0, linebreak: 0,
  begingroup: 0, endgroup: 0, bgroup: 0, egroup: 0, makeatletter: 0, makeatother: 0, raggedcolumns: 0, nointerlineskip: 0, offinterlineskip: 0,
  needspace: 1, Needspace: 1, sbox: 2, savebox: 2, index: 1, typeout: 1, message: 1, wlog: 1, PackageInfo: 2, PackageWarning: 2,
  PackageWarningNoLine: 2, ClassWarning: 2, ClassInfo: 2, GenericWarning: 2, GenericInfo: 2, newsavebox: 1, newlength: 1, newcount: 1, enlargethispage: 1, hyphenation: 1, pagestyle: 1, thispagestyle: 1, stepcounter: 1, refstepcounter: 1, bookmark: 1, pagenumbering: 1, hypersetup: 1, sisetup: 1,
  setlength: 2, addtolength: 2, setcounter: 2, addtocounter: 2, renewcommand: 2, newcommand: 2, providecommand: 2, markboth: 2, captionsetup: 1, setstretch: 1, tcbset: 1, markright: 1,
  addcontentsline: 3, definecolor: 3, colorlet: 2, vphantom: 1, hypertarget: 1, pdfbookmark: 2, setlist: 1, glsadd: 1, nocite: 1, newpage: 0, clearpage: 0, cleardoublepage: 0,
};
const TV_REF = ['ref', 'eqref', 'pageref', 'cref', 'Cref', 'autoref', 'nameref', 'cite', 'citep', 'citet', 'parencite', 'textcite', 'autocite'];
const TV_PRIMITIVE = /\\(dimen|advance|ifdim|ifnum|ifx|ifodd|ifcase|penalty|vskip|hskip|expandafter|csname|pagegoal|pagetotal|futurelet|let|def|loop|foreach)(?![a-zA-Z])/;
const slotTex = k => `\uE000${k}\uE001`;

// definitions an environment makes for what is inside it (pasexemplos
// redefines \itemreal and vcomentario): set by the page as it draws
let TV_SCOPE = { defs: {}, envcode: {} };
let tvDefsCache = { base: null, scope: null, all: {} };
function tvDefs() {
  const base = (S.styles && S.styles['#defs']) || {};
  if (tvDefsCache.base !== base || tvDefsCache.scope !== TV_SCOPE) tvDefsCache = { base, scope: TV_SCOPE, all: { ...base, ...TV_SCOPE.defs } };
  return tvDefsCache.all;
}
function tvEnvCode(env) { return TV_SCOPE.envcode[env] || ((S.styles && S.styles['#envcode']) || {})[env]; }

// "Seção 2", "(3)", "[7]": numbers from the .aux of the last build
function refText(name, key) {
  const L = (typeof PG !== 'undefined' && PG.layout) || {};
  const lab = k => (L.labels && L.labels[k]) || '??';
  const keys = key.split(',').map(k => k.trim());
  if (/cite/.test(name)) return '[' + keys.map(k => (L.cites && L.cites[k]) || '?').join(', ') + ']';
  if (name === 'pageref') return (L.label_pages && L.label_pages[keys[0]]) || '??';
  if (name === 'eqref') return `(${lab(keys[0])})`;
  if (name === 'autoref' || name === 'cref' || name === 'Cref') {
    const kinds = { fig: 'Figura', tab: 'Tabela', eq: 'Equação', sec: 'Seção', sub: 'Seção', cap: 'Capítulo', ch: 'Capítulo', chap: 'Capítulo', app: 'Apêndice' };
    const k = kinds[(keys[0].match(/^([a-z]+):/i) || [])[1]];
    return (k ? (name === 'cref' ? k.toLowerCase() : k) + ' ' : '') + keys.map(lab).join(', ');
  }
  return lab(keys[0]);
}

// xcolor expression: "azul", "red!4", "azul!20!black"
function tvColor(expr) {
  const C = (S.styles && S.styles['#colors']) || {};
  const rgb = n => { const h = C[n.trim()]; return h && [1, 3, 5].map(i => parseInt(h.slice(i, i + 2), 16)); };
  const p = expr.split('!');
  let c = rgb(p[0]);
  if (!c) return '';
  for (let k = 1; k < p.length; k += 2) {
    const t = parseFloat(p[k]) / 100, o = p[k + 1] ? rgb(p[k + 1]) : [255, 255, 255];
    if (isNaN(t) || !o) return '';
    c = c.map((v, i) => v * t + o[i] * (1 - t));
  }
  return `rgb(${c.map(Math.round).join(',')})`;
}

// LaTeX length -> CSS (1pt = var(--pt)); null when it isn't a plain length
function tvLen(s) {
  const m = s.trim().match(/^(-?[\d.]*)\s*(pt|bp|mm|cm|in|em|ex|\\(?:linewidth|textwidth|columnwidth|hsize|baselineskip|textheight|paperheight|vsize))/);
  if (!m) return null;
  const v = m[1] === '' ? 1 : m[1] === '-' ? -1 : parseFloat(m[1]);
  const pt = { pt: 1, bp: 1.00375, mm: 2.84528, cm: 28.4528, in: 72.27 }[m[2]];
  if (pt) return `calc(${(v * pt).toFixed(3)} * var(--pt, 1.33px))`;
  if (m[2] === 'em') return v + 'em';
  if (m[2] === 'ex') return v * 0.43 + 'em';
  if (m[2] === '\\baselineskip') return `calc(${v} * var(--bs))`;
  if (m[2] === '\\textheight' || m[2] === '\\vsize') return `calc(${v} * var(--th, 560px))`;
  if (m[2] === '\\paperheight') return `calc(${v} * var(--th, 560px) * 1.3)`;
  return v * 100 + '%';
}

// Size an <img> the way \includegraphics[opts] sizes it. With width and
// height and keepaspectratio, the image is as large as fits in both: known
// only once the picture loads (its proportion).
function sizeImg(img, o) {
  const get = k => { const m = o.match(new RegExp('(?:^|,)\\s*' + k + '\\s*=\\s*([^,]+)')); return m ? tvLen(m[1]) : null; };
  const w = get('width'), h = get('height'), keep = /keepaspectratio/.test(o);
  const sc = (o.match(/(?:^|,)\s*scale\s*=\s*([\d.]+)/) || [])[1];
  img.style.width = ''; img.style.height = '';
  if (w && h && keep) {
    const fit = () => { const r = img.naturalHeight / img.naturalWidth; if (r > 0) img.style.width = `min(${w}, calc(${h} / ${r.toFixed(5)}))`; };
    img.style.width = w;
    if (img.complete && img.naturalWidth) fit(); else img.addEventListener('load', fit, { once: true });
  } else if (w && h) {
    img.style.width = w; img.style.height = h;
  } else if (w) img.style.width = w;
  else if (h) img.style.height = h;
  else if (sc) {
    // graphicx without a size: the file's own size (72 dpi when it has none)
    const fit = () => { img.style.width = `calc(${(img.naturalWidth * +sc).toFixed(2)} * var(--pt, 1.33px))`; };
    if (img.complete && img.naturalWidth) fit(); else img.addEventListener('load', fit, { once: true });
  }
}

// end of the {group} or [group] that opens at i
function tvClose(s, i) {
  const o = s[i], c = o === '{' ? '}' : ']';
  let d = 0;
  for (let j = i; j < s.length; j++) {
    const ch = s[j];
    if (ch === '\\') { j++; continue; }
    if (ch === '%') { while (j < s.length && s[j] !== '\n') j++; continue; }
    if (o === '[' ? ch === '{' : ch === o) d++;
    else if (o === '[' && ch === '}') d--;
    else if (ch === c && (o === '{' ? --d === 0 : d === 0)) return j;
  }
  return -1;
}

// \macro with its arguments in place; null when the arguments don't match
function tvExpand(def, args) {
  let k = 0;
  const vals = [];
  for (let n = 0; n < def.n; n++) {
    if (n === 0 && def.opt != null) {
      if (args[k] && args[k].opt) vals.push(args[k++].v); else vals.push(def.opt);
      continue;
    }
    while (args[k] && args[k].opt) k++;
    if (!args[k]) return null;
    vals.push(args[k++].v);
  }
  return { tex: def.body.replace(/#(#|\d)/g, (m, d) => (d === '#' ? '#' : vals[d - 1] ?? '')), used: k };
}

// Booleans of etoolbox turned on where the text is (\booltrue{vcontexto} in
// the environments around it): set by the page as it draws each block.
let TV_BOOLS = new Set();
// \ifbool{x}{yes}{no} and \notbool resolved in the text, in order, following
// \booltrue / \boolfalse met on the way; the code of an environment can open
// a box in one branch and close it in another, so this is done on the text
function tvBools(s, bools) {
  if (!/\\(ifbool|notbool|booltrue|boolfalse)\b/.test(s)) return s;
  const b = new Set(bools);
  let out = '', i = 0, guard = 0;
  while (i < s.length && guard++ < 5000) {
    const m = /\\(ifbool|notbool|booltrue|boolfalse)\s*\{([^{}]*)\}/g;
    m.lastIndex = i;
    const r = m.exec(s);
    if (!r) { out += s.slice(i); break; }
    out += s.slice(i, r.index);
    let j = r.index + r[0].length;
    const name = r[2].trim();
    if (r[1] === 'booltrue' || r[1] === 'boolfalse') {
      if (r[1] === 'booltrue') b.add(name); else b.delete(name);
      i = j;
      continue;
    }
    const grp = () => { while (/\s/.test(s[j] || '')) j++; if (s[j] !== '{') return null; const e = tvClose(s, j); if (e < 0) return null; const g = s.slice(j + 1, e); j = e + 1; return g; };
    const yes = grp(), no = grp();
    if (yes == null || no == null) { out += r[0]; i = r.index + r[0].length; continue; }
    const on = b.has(name) === (r[1] === 'ifbool');
    // the chosen branch goes back into the text (it may hold more conditions)
    s = out + (on ? yes : no) + s.slice(j);
    i = out.length;
  }
  return out;
}

// \ifdim (a measurement: "does the label fit on one line?") can't be decided
// here: take the \else branch, which in HTML adapts by itself (a pill that
// grows to the full width when the text wraps); without \else, nothing
const TV_MACRO_IFS = /^if(bool|strempty|strequal|blank|defempty|defstring|csdef|def|undef|boolexpr|csempty|numcomp|dimcomp|toggle|ltxcounter|ltxmacro|csstring|deftok)$/;
function tvIfdim(s) {
  let guard = 0;
  for (let a = s.indexOf('\\ifdim'); a >= 0 && guard++ < 200; a = s.indexOf('\\ifdim', a)) {
    let depth = 0, els = -1, fi = -1;
    const re = /\\(if[a-zA-Z]*|else|fi)(?![a-zA-Z])/g;
    re.lastIndex = a;
    let m;
    while ((m = re.exec(s))) {
      const t = m[1];
      if (t.startsWith('if') && !TV_MACRO_IFS.test(t)) depth++;
      else if (t === 'else' && depth === 1 && els < 0) els = m.index;
      else if (t === 'fi' && --depth === 0) { fi = m.index; break; }
    }
    if (fi < 0) break;
    const keep = els >= 0 ? s.slice(els + 5, fi) : '';
    s = s.slice(0, a) + keep + s.slice(fi + 3);
  }
  return s;
}

function texInto(root, src, opt = {}) {
  src = tvIfdim(tvBools(src, TV_BOOLS));
  const st = { bad: false, visible: false, par: false, used: new Set() };
  let steps = 0;
  const box = (parent, cls) => { const e = el('span', cls); parent.append(e); return e; };
  const text = (parent, t) => {
    if (!t) return;
    parent.append(document.createTextNode(t));
    if (/[^\s\u200b]/.test(t)) st.visible = true;
  };
  const breakLine = parent => { box(parent, 'tv-par'); if (!st.visible) st.par = true; };

  function run(s, parent, depth) {
    let cur = parent, i = 0;
    if (depth > 24) { st.bad = true; return; }
    const nest = style => { const e = box(cur, ''); Object.assign(e.style, style); cur = e; return e; };
    const ws = () => { while (i < s.length && /\s/.test(s[i])) i++; };
    // next argument: {group}, or a single token
    const arg = () => {
      ws();
      if (s[i] === '{') { const e = tvClose(s, i); if (e < 0) { i = s.length; return ''; } const a = s.slice(i + 1, e); i = e + 1; return a; }
      if (s[i] === '\\') { const m = s.slice(i).match(/^\\([a-zA-Z]+|.)/); i += m ? m[0].length : 1; return m ? m[0] : ''; }
      return s[i++] || '';
    };
    const optArg = () => {
      const k = i; ws();
      if (s[i] !== '[') { i = k; return null; }
      const e = tvClose(s, i);
      if (e < 0) { i = k; return null; }
      const a = s.slice(i + 1, e); i = e + 1; return a;
    };
    const sub = (tex, style, cls) => { const e = box(cur, cls); Object.assign(e.style, style || {}); run(tex, e, depth + 1); return e; };

    while (i < s.length) {
      if (++steps > 20000) { st.bad = true; return; }
      const c = s[i];
      if (c === '\uE000') {
        const e = s.indexOf('\uE001', i), k = s.slice(i + 1, e);
        const n = opt.slot && opt.slot(k, st.used.has(k));
        if (n) { cur.append(n); st.visible = true; }
        st.used.add(k);
        i = e + 1;
      } else if (c === '%') {
        while (i < s.length && s[i] !== '\n') i++;
        i++; while (s[i] === ' ' || s[i] === '\t') i++;
      } else if (/\s/.test(c)) {
        const m = s.slice(i).match(/^\s+/)[0];
        i += m.length;
        const last = cur.lastChild;
        if ((m.match(/\n/g) || []).length > 1) breakLine(cur);
        // spaces at the start of a line are not printed (and would open an empty one here)
        else if (last && last.nodeType === 1 && (/^tv-(par|v)$/.test(last.className) || last.tagName === 'BR')) continue;
        else if (last || st.visible) text(cur, ' ');
      } else if (c === '{') {
        const e = tvClose(s, i);
        if (e < 0) { i++; continue; }
        sub(s.slice(i + 1, e));
        i = e + 1;
      } else if (c === '}') i++;
      else if (c === '$') {
        const two = s[i + 1] === '$', d = two ? '$$' : '$';
        const e = s.indexOf(d, i + d.length);
        if (e < 0) { i += d.length; continue; }
        math(cur, s.slice(i + d.length, e), two);
        i = e + d.length;
      } else if (c === '~') { text(cur, '\u00a0'); i++; }
      else if (c === '`' || c === "'") {
        const two = s[i + 1] === c;
        text(cur, c === '`' ? (two ? '“' : '‘') : two ? '”' : '’'); i += two ? 2 : 1;
      } else if (c === '-') {
        const n = s.slice(i).match(/^-{1,3}/)[0].length;
        text(cur, ['-', '–', '—'][n - 1]); i += n;
      } else if (c === '&') { st.bad = true; i++; }
      else if (c !== '\\') {
        const m = s.slice(i).match(/^[^\\{}$%~`'\-&\s\uE000]+/);
        text(cur, m ? m[0] : c); i += m ? m[0].length : 1;
      } else command();
    }

    function command() {
      const m = s.slice(i).match(/^\\([a-zA-Z@]+)\*?/);
      if (!m) {
        const ch = s[i + 1] || '';
        i += 2;
        if ('%&#_${}'.includes(ch)) text(cur, ch);
        else if (ch === ',') text(cur, '\u2009');
        else if (';:>'.includes(ch)) text(cur, '\u2005');
        else if (/\s/.test(ch)) text(cur, ' ');
        else if (ch === '\\') { if (s[i] === '*') i++; optArg(); cur.append(document.createElement('br')); }
        else if (ch === '(' || ch === '[') {
          const d = ch === '(' ? '\\)' : '\\]', e = s.indexOf(d, i);
          if (e >= 0) { math(cur, s.slice(i, e), ch === '['); i = e + 2; }
        } else if (TV_ACCENT[ch]) text(cur, (arg().replace(/^\\i$/, 'ı') + TV_ACCENT[ch]).normalize('NFC'));
        return;
      }
      const name = m[1];
      i += m[0].length;
      const at = i;
      ws();
      // \includegraphics redefined locally adds options to it: drawn below
      const D = name !== 'includegraphics' && tvDefs()['\\' + name];
      if (D) {
        // a macro of the document: put its definition in place
        const args = [];
        for (;;) {
          const k = i;
          const o = optArg();
          if (o != null && args.length === 0 && D.opt != null) { args.push({ opt: true, v: o }); continue; }
          i = k;
          if (args.filter(a => !a.opt).length >= D.n - (D.opt != null ? 1 : 0)) break;
          ws();
          if (i >= s.length) break;
          args.push({ v: arg() });
        }
        // written with TeX primitives (page arithmetic, conditionals): can't be drawn
        // (\ifbool and \ifdim are settled first: see tvBools, tvIfdim)
        const body = tvIfdim(tvBools(D.body, TV_BOOLS));
        if (TV_PRIMITIVE.test(body)) { st.bad = true; return; }
        const x = tvExpand({ ...D, body }, args);
        if (!x) { st.bad = true; return; }
        run(tvIfdim(tvBools(x.tex, TV_BOOLS)), box(cur, ''), depth + 1);
        // declarations made by a macro without braces go on after it
        const last = cur.lastChild;
        if (!D.n && last && last.childNodes.length === 1 && !last.textContent && last.firstChild.nodeType === 1 && last.firstChild.getAttribute('style')) cur = last.firstChild;
        return;
      }
      if (TV_SYM[name] != null) { text(cur, TV_SYM[name]); return; }
      if (TV_DECL[name]) { nest(TV_DECL[name]); return; }
      if (TV_SIZE[name]) { nest({ fontSize: `calc(${TV_SIZE[name]} * var(--fs, 1em))` }); return; }
      if (TV_WRAP[name]) { sub(arg(), TV_DECL[TV_WRAP[name]]); return; }
      if (name in TV_SILENT) { if (TV_SILENT[name]) { optArg(); for (let k = 0; k < TV_SILENT[name]; k++) { arg(); optArg(); } } return; }
      if (TV_REF.includes(name)) { while (optArg() != null); const e = box(cur, ''); e.style.color = (S.styles && S.styles['#link']) || ''; text(e, refText(name, arg())); return; }
      switch (name) {
        case 'par': case 'endgraf': case 'newline': breakLine(cur); return;
        case 'smallskip': case 'medskip': case 'bigskip': breakLine(cur); box(cur, 'tv-v').style.height = `calc(${{ smallskip: 3, medskip: 6, bigskip: 12 }[name]} * var(--pt, 1.33px))`; return;
        case 'vspace': case 'addvspace': {
          const h = tvLen(arg());
          if (h) { const v = box(cur, 'tv-v'); if (/\(-|^-/.test(h)) v.style.marginTop = h; else v.style.height = h; }
          return;
        }
        case 'hspace': { const w = tvLen(arg()); if (w) box(cur, 'tv-h').style.marginLeft = w; return; }
        case 'vfill': return;
        case 'hfill': case 'hfil': nest({}).className = 'tv-right'; return;
        case 'centering': case 'raggedright': case 'raggedleft': case 'filcenter': case 'filleft': case 'filright': {
          nest({ textAlign: { centering: 'center', filcenter: 'center', raggedleft: 'right', filleft: 'right' }[name] || 'left' }).className = 'tv-block';
          return;
        }
        case 'fontsize': { const a = tvLen(arg().replace(/^([\d.]+)$/, '$1pt')); arg(); if (a) nest({ fontSize: a, lineHeight: '1.15' }); return; }
        case 'color': { optArg(); nest({ color: tvColor(arg()) }); return; }
        case 'textcolor': { optArg(); const k = tvColor(arg()); sub(arg(), { color: k }); return; }
        case 'colorbox': { const k = tvColor(arg()); sub(arg(), { background: k }, 'tv-cbox'); st.visible = true; return; }
        case 'fcolorbox': { const f = tvColor(arg()), k = tvColor(arg()); sub(arg(), { background: k, outline: `1px solid ${f}` }, 'tv-cbox'); return; }
        case 'fbox': case 'framebox': optArg(); optArg(); sub(arg(), { outline: '1px solid currentColor' }, 'tv-cbox'); return;
        case 'mbox': case 'hbox': case 'text': case 'ensuremath': case 'uppercase': case 'MakeUppercase': case 'tcbox': optArg(); sub(arg(), /upper/i.test(name) ? { textTransform: 'uppercase' } : null); return;
        case 'leftskip': case 'rightskip': case 'parindent': case 'parskip': case 'baselineskip': case 'lineskip': case 'hangindent':
        case 'hangafter': case 'emergencystretch': case 'tolerance': case 'pretolerance': case 'hyphenpenalty': case 'exhyphenpenalty':
        case 'linepenalty': case 'clubpenalty': case 'widowpenalty': case 'parfillskip': case 'spaceskip': case 'xspaceskip': case 'looseness': {
          // register assignment (\leftskip=3mm plus 1fil): prints nothing
          // a number with its unit (a register name only right after the number:
          // \clubpenalty=10000\widowpenalty=... is two assignments)
          const DIM = '\\\\(?:linewidth|textwidth|columnwidth|hsize|baselineskip|parindent|parskip|textheight)';
          const m = s.slice(i).match(new RegExp(`^\\s*=?\\s*((?:-?[\\d.]+\\s*(?:pt|bp|mm|cm|in|em|ex|sp|fil+|${DIM})?)|${DIM}|\\\\[a-zA-Z@]+)(\\s*plus\\s*-?[\\d.]*\\s*(?:pt|mm|cm|em|ex|fil+|${DIM}))?(\\s*minus\\s*-?[\\d.]*\\s*(?:pt|mm|cm|em|ex|fil+|${DIM}))?`));
          if (m) {
            i += m[0].length;
            const len = tvLen(m[1] || '');
            if (len && name === 'leftskip') nest({ display: 'block', paddingLeft: len });
            else if (len && name === 'rightskip') nest({ display: 'block', paddingRight: len });
          }
          return;
        }
        case 'qrcode': {
          // qrcode package: a square of the given height (a drawn pattern, not
          // a readable code: the PDF has the real one)
          const o = optArg() || '', url = arg();
          const h = tvLen(((o.match(/height\s*=\s*([^,]+)/) || [])[1] || '2cm').trim()) || 'calc(56.9 * var(--pt, 1.33px))';
          let x = 0; for (const ch of url) x = (x * 31 + ch.charCodeAt(0)) >>> 0;
          const n = 21, cells = [];
          const fin = (r, c) => (r < 7 && c < 7) || (r < 7 && c >= n - 7) || (r >= n - 7 && c < 7);
          for (let r = 0; r < n; r++) for (let c = 0; c < n; c++) {
            let on;
            if (fin(r, c)) { const rr = r % (n - 7) , cc = c % (n - 7); const a = Math.min(r < 7 ? r : r - (n - 7), 6), b = Math.min(c < 7 ? c : c - (n - 7), 6); void rr; void cc; on = a === 0 || a === 6 || b === 0 || b === 6 || (a >= 2 && a <= 4 && b >= 2 && b <= 4); }
            else { x = (x * 1103515245 + 12345) >>> 0; on = (x >>> 16) & 1; }
            if (on) cells.push(`<rect x="${c}" y="${r}" width="1" height="1"/>`);
          }
          const e = box(cur, 'tv-qr');
          e.innerHTML = `<svg viewBox="0 0 ${n} ${n}" shape-rendering="crispEdges" fill="currentColor">${cells.join('')}</svg>`;
          Object.assign(e.style, { display: 'inline-block', width: h, height: h, verticalAlign: 'bottom' });
          e.firstChild.style.cssText = 'width:100%;height:100%;display:block';
          st.visible = true;
          return;
        }
        case 'setbox': {
          // \setbox\x=\vbox{...}: a measurement, nothing printed
          const m = s.slice(i).match(/^\s*(\\[a-zA-Z@]+|\d+)\s*=?\s*(\\[a-zA-Z]+)?\s*/);
          if (m) i += m[0].length;
          while (s[i] === ' ') i++;
          if (s[i] === '{') arg();
          return;
        }
        case 'global': case 'immediate': return;
        case 'write': { arg(); arg(); return; }
        case 'tikz': {
          // the common label: \tikz[baseline=..]\node[fill=c, text=white, font=.., rounded corners=4pt, inner xsep=6pt](p){Text};
          optArg(); ws();
          if (s.startsWith('\\node', i)) {
            i += 5;
            const o = optArg() || '';
            ws();
            if (s[i] === '(') { const e = s.indexOf(')', i); i = e < 0 ? s.length : e + 1; ws(); }
            if (s[i] === '{') {
              const t = arg();
              ws(); if (s[i] === ';') i++;
              const v = k => (o.match(new RegExp('(?:^|,)\\s*' + k + '\\s*=\\s*([^,]+)')) || [])[1];
              const fill = v('fill'), tc = v('text'), rc = v('rounded corners'), xs = v('inner xsep') || v('inner sep'), ys = v('inner ysep') || v('inner sep');
              const style = { display: 'inline-block', lineHeight: '1.1' };
              if (fill) style.background = tvColor(fill.trim());
              if (tc) style.color = tvColor(tc.trim());
              if (rc) style.borderRadius = tvLen(rc) || '';
              style.padding = `${(ys && tvLen(ys)) || 'calc(3.33 * var(--pt, 1.33px))'} ${(xs && tvLen(xs)) || 'calc(3.33 * var(--pt, 1.33px))'}`;
              const f = v('font') || '';
              const e = sub(t, style, 'tv-node');
              // font=\sffamily\bfseries\small: the declarations, in that node only
              for (const d of f.match(/\\[a-zA-Z]+/g) || []) {
                const n = d.slice(1);
                if (TV_DECL[n]) Object.assign(e.style, TV_DECL[n]);
                else if (TV_SIZE[n]) e.style.fontSize = TV_SIZE[n] + 'em';
              }
              st.visible = true;
              return;
            }
          }
          // any other drawing: nothing to show here (the PDF has it)
          st.bad = true;
          if (s[i] === '{') arg(); else { const e = s.indexOf(';', i); i = e < 0 ? s.length : e + 1; }
          return;
        }
        case 'makebox': {
          const w = optArg(), a = optArg();
          sub(arg(), w && tvLen(w) ? { display: 'inline-block', width: tvLen(w), textAlign: { l: 'left', r: 'right' }[a] || 'center', whiteSpace: 'nowrap' } : null);
          return;
        }
        case 'parbox': { while (optArg() != null); const w = tvLen(arg()); sub(arg(), { display: 'inline-block', verticalAlign: 'middle', width: w || '' }); return; }
        case 'raisebox': arg(); optArg(); optArg(); sub(arg()); return;
        case 'rule': { optArg(); const w = tvLen(arg()), h = tvLen(arg()); if (w && h) { Object.assign(box(cur, 'tv-rule').style, { width: w, height: h }); st.visible = true; } return; }
        case 'hrule': case 'hrulefill': box(cur, 'tv-hr'); return;
        case 'underline': case 'uline': sub(arg(), { textDecoration: 'underline' }); return;
        case 'textsuperscript': case 'textsubscript': { const e = document.createElement(name === 'textsuperscript' ? 'sup' : 'sub'); cur.append(e); run(arg(), e, depth + 1); return; }
        case 'href': arg(); sub(arg()); return;
        case 'hyperref': optArg(); sub(arg()); return;
        case 'url': case 'nolinkurl': case 'path': sub(arg().replace(/[_%#&]/g, x => '\\' + x).replace(/\\\\/g, '\\'), TV_DECL.ttfamily); return;
        case 'label': st.label = arg(); return;
        case 'caption': {
          optArg();
          const t = arg();
          const lab = (s.match(/\\label\s*\{([^}]*)\}/) || [])[1];
          const e = box(cur, 'tv-cap');
          e.append(capLabel(opt.capname || 'Figura', lab, t));
          capStyle(e);
          run(t, e, depth + 1);
          st.visible = true;
          return;
        }
        case 'includegraphics': {
          let o = optArg() || '';
          const f = arg().trim();
          // a local redefinition, \renewcommand{\includegraphics}[2][]{\Orig[#1,width=.96\linewidth]{#2}}:
          // its options come after the ones written (later keys win, as in graphicx)
          const loc = tvDefs()['\\includegraphics'];
          const extra = loc && (loc.body.match(/\[#1,([^\]]*)\]\s*\{#2\}/) || [])[1];
          if (extra) o = o ? o + ',' + extra : extra;
          const img = el('img', 'tv-img');
          img.src = `/api/img?doc=${encodeURIComponent(S.path)}&name=${encodeURIComponent(f)}`;
          img.draggable = false;
          img.dataset.file = f;
          img.onerror = () => img.replaceWith(el('span', 'mimg missing', 'Image not found: ' + f));
          // the same size rules as graphicx: width, height, keepaspectratio, scale
          sizeImg(img, o);
          cur.append(img); st.visible = true;
          return;
        }
        case 'SI': case 'si': case 'qty': case 'unit': case 'num': case 'ang': {
          optArg(); let src2 = '\\' + name;
          for (let k = /^(si|unit|num|ang)$/.test(name) ? 1 : 2; k; k--) src2 += `{${arg()}}`;
          text(cur, siText(src2)); return;
        }
        case 'ce': katexInto(box(cur, ''), `\\ce{${arg()}}`, false); st.visible = true; return;
        case 'footnote': case 'footnotemark': { const a = name === 'footnote' ? (optArg(), arg()) : optArg(); void a; const e = document.createElement('sup'); e.className = 'fn-n'; cur.append(e); st.visible = true; return; }
        case 'ifstrempty': case 'ifblank': { const a = arg(), y = arg(), n = arg(); run(a.trim() ? n : y, box(cur, ''), depth + 1); return; }
        case 'ifdefempty': { const d = tvDefs()[arg().trim()], y = arg(), n = arg(); run(d && d.body.trim() ? n : y, box(cur, ''), depth + 1); return; }
        case 'ifstrequal': { const a = arg(), b = arg(), y = arg(), n = arg(); run(a === b ? y : n, box(cur, ''), depth + 1); return; }
        case 'begin': {
          const env = arg(), close = `\\end{${env}}`, open = `\\begin{${env}}`;
          let d = 1, k = i;
          while (d) {
            const e = s.indexOf(close, k), o = s.indexOf(open, k);
            if (e < 0) { st.bad = true; i = s.length; return; }
            if (o >= 0 && o < e) { d++; k = o + open.length; } else { d--; k = e + close.length; }
          }
          const end = k;
          let body = s.slice(i, end - close.length);
          const style = {
            center: { textAlign: 'center' }, flushleft: { textAlign: 'left' }, flushright: { textAlign: 'right' }, quote: { padding: '0 2.5em' }, small: { fontSize: '.913em' }, footnotesize: { fontSize: '.822em' },
          }[env];
          if (env === 'minipage') {
            while (optArg() != null);
            const w = tvLen(arg());
            body = s.slice(i, end - close.length);
            sub(body, { display: 'inline-block', width: w || '', verticalAlign: 'top' });
          } else if (/^(figure|table|wrapfigure)\*?$/.test(env)) { optArg(); sub(s.slice(i, end - close.length), null, 'tv-block'); }
          else if (env === 'itemize' || env === 'enumerate') {
            optArg();
            const items = s.slice(i, end - close.length).split(/\\item\b/).slice(1);
            items.forEach((t, n) => { const e = box(cur, 'tv-item'); e.append(el('span', 'tv-mark', env === 'itemize' ? '•' : n + 1 + '.')); run(t, e, depth + 1); });
          } else if (style) sub(body, style, 'tv-block');
          else if (S.styles && S.styles[env] && S.styles[env].tcb) {
            // a box of the preamble used inside a macro: its color, corners and padding
            const b = S.styles[env], pt = v => `calc(${v} * var(--pt, 1.33px))`;
            while (optArg() != null);
            body = s.slice(i, end - close.length);
            sub(body, {
              display: 'block', background: b.colback || '', borderRadius: pt(b.arc ?? 2.85),
              padding: `${pt((b.top ?? 5.69) + (b.boxsep ?? 0))} ${pt((b.right ?? 11.38) + (b.boxsep ?? 0))} ${pt((b.bottom ?? 5.69) + (b.boxsep ?? 0))} ${pt((b.left ?? 11.38) + (b.boxsep ?? 0))}`,
              margin: `${pt(b.before_skip ?? 4.1)} 0 ${pt(b.after_skip ?? 4.1)}`,
              border: b.frame_hidden || !b.colframe ? '' : `${pt(b.boxrule ?? 0.4)} solid ${b.colframe}`,
            }, 'tv-block tv-box');
          } else if (S.styles && tvEnvCode(env)) {
            // an environment of the preamble: its opening code, the text, its closing code
            const c = tvEnvCode(env), vals = [];
            for (let n = 0; n < (c.nargs || 0); n++) {
              if (n === 0 && c.optarg != null) { const o = optArg(); vals.push(o ?? c.optarg); } else vals.push(arg());
            }
            body = s.slice(i, end - close.length);
            // +b: the body is the last argument of the code, not after it
            if (c.bodyarg) vals.push(body);
            const fill = t => t.replace(/#(\d)/g, (m, d) => vals[d - 1] ?? '');
            const code = tvBools(fill(c.begin) + (c.bodyarg ? '' : body) + fill(c.end), TV_BOOLS);
            if (depth < 20) sub(code, null, 'tv-block'); else st.bad = true;
          } else st.bad = true;
          i = end;
          return;
        }
        default: {
          if (/^the[a-z]+$/.test(name) && opt.counters && opt.counters[name]) { text(cur, opt.counters[name]); return; }
          if (name === 'chaptertitlename' || name === 'chaptername') { text(cur, 'Capítulo'); return; }
          // \hsize=\linewidth, \count@=3, \PASNaProvaLinhas=\prevgraf: an
          // assignment to a register prints nothing
          const asg = s.slice(i).match(/^\s*=\s*(-?[\d.]+\s*(pt|mm|cm|em|ex|bp|sp|in)?|\\[a-zA-Z@]+)/);
          if (asg) { i += asg[0].length; return; }
          // unknown: the text of its arguments, if any, is the best guess
          st.bad = true;
          i = at;
          if (s[i] === '{') sub(arg());
        }
      }
    }
  }
  function math(parent, tex, display) {
    if (tex.includes('\uE000')) { st.bad = true; return; }
    const e = box(parent, '');
    katexInto(e, tex, display);
    st.visible = true;
  }
  run(src, root, 0);
  return st;
}

// \small\itshape\color{x}: only the declarations, onto a node
function applyDecls(node, tex) {
  const e = el('span');
  texInto(e, tex);
  let w = e;
  while (w) {
    for (const p of ['fontWeight', 'fontStyle', 'fontVariant', 'fontFamily', 'fontSize', 'color']) if (w.style[p]) node.style[p] = w.style[p];
    w = [...w.children].find(x => x.getAttribute('style'));
  }
}

// "Figura 4: " as \captionsetup asks; the number comes from the last build, by
// \label or, without one, by the text of the caption
// \captionsetup options: several calls add up, the last value of a key wins
function capOpt(k) {
  const o = (S.styles && S.styles['#caption']) || '';
  const re = new RegExp('(?:^|[,\\s])' + k + '\\s*=\\s*(\\{(?:[^{}]|\\{[^}]*\\})*\\}|[^,]+)', 'g');
  let m, v = '';
  while ((m = re.exec(o))) v = m[1].trim();
  return v.replace(/^\{|\}$/g, '');
}
function capLabel(name, key, title) {
  const L = (typeof PG !== 'undefined' && PG.layout) || {};
  let n = key && L.labels && L.labels[key];
  if (!n && L.toc && title != null) {
    const k = plainTitle(title), kind = name === 'Tabela' ? 'table' : 'figure';
    const t = L.toc.find(x => x[0] === kind && plainTitle(x[2]) === k);
    n = t && t[1];
  }
  // labelsep of the caption package: colon (default), period, space, quad, endash
  const sep = { period: '. ', space: ' ', quad: '\u2003', endash: ' \u2013 ', newline: ' ', none: '' }[capOpt('labelsep')] ?? ': ';
  const e = el('span', 'cap-l', `${name}${n ? ' ' + n : ''}${sep}`);
  e.dataset.name = name;
  const lf = capOpt('labelfont');
  if (/\bbf\b/.test(lf)) e.style.fontWeight = '700';
  if (/\bit\b/.test(lf)) e.style.fontStyle = 'italic';
  const c = (lf.match(/color\s*=\s*\{?([\w!]+)/) || [])[1];
  if (c) e.style.color = tvColor(c);
  return e;
}
function capStyle(node) {
  const f = capOpt('font');
  const z = (f.match(/footnotesize|small|scriptsize|large/) || [])[0];
  if (z) node.style.fontSize = `calc(${TV_SIZE[z]} * var(--fs, 1em))`;
  if (/\bit\b/.test(f)) node.style.fontStyle = 'italic';
  const sk = tvLen((capOpt('skip').match(/^[\d.]+pt$/) || [])[0] || '');
  if (sk) node.style.marginTop = sk;
  const j = capOpt('justification');
  if (j === 'raggedright' || (capOpt('singlelinecheck') === 'false' && !j)) {
    // not centered even when short: the full line, from the left
    Object.assign(node.style, { textAlign: 'left', display: 'block', marginLeft: '0', marginRight: '0' });
  }
  else if (j === 'centering') node.style.textAlign = 'center';
}
