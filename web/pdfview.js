'use strict';
// Real page: after a build, the editor shows the compiled PDF pages of the
// open file, so what you see is the book. The PDF is compiled with images as
// empty frames (fast, light); the pictures are laid over them from their
// files, at the place and size LaTeX gave them (the build records each
// \includegraphics). Drag an image's corner to change its width: it is
// written in the open file and the book compiles again. Double-click the text to
// edit that passage.

// the real page is the default; "Edit text" lasts until the next build
const PV = { on: true, seq: null, obs: null, s: 1, built: null };
try { localStorage.removeItem('tex-editor:realpage'); } catch (_) { /* no storage */ }

const RASTER = /\.(png|jpe?g|webp|gif)$/i;

// an image placed by a drawing (inside a tikz node) reports a wrong place:
// only those that fall inside the page are laid over it
function imgOnPage(m) {
  const L = PG.layout;
  // a picture the size of the paper (a cover, \paperwidth x \paperheight)
  // fills the page, wherever the drawing says it is
  if (Math.abs(m.x1 - m.x0 - L.page_w) < 3 && Math.abs(m.y1 - m.y0 - L.page_h) < 3) { m.x1 -= m.x0; m.y1 -= m.y0; m.x0 = 0; m.y0 = 0; }
  return m.x0 > -2 && m.y0 > -2 && m.x1 < L.page_w + 2 && m.y1 < L.page_h + 2 && m.x1 - m.x0 > 1;
}

// pages of the open file: from its first to its last block in the PDF
function pvPages() {
  const L = PG.layout;
  if (!L || !L.blocks) return [];
  // how much of each page the file covers: a command alone at the end of the
  // previous chapter's page (\PASPrepararExemplos) doesn't bring that page in
  const area = new Map();
  for (const x of L.blocks) for (const r of x.r || []) area.set(r[0], (area.get(r[0]) || 0) + (r[3] - r[1]) * (r[4] - r[2]));
  const real = [...area].filter(([, v]) => v > 400).map(([p]) => p);
  if (!real.length) return [];
  const a = Math.min(...real), b = Math.max(...real);
  const out = [];
  for (let p = a; p <= b; p++) out.push(p);
  return out;
}

// images of the open file: on its pages and inside one of its blocks
function pvImages() {
  const L = PG.layout;
  if (!L || !L.images) return [];
  const pages = new Set(pvPages());
  return L.images
    .filter(m => pages.has(m.p) && imgOnPage(m) && blockAt(m.p, (m.x0 + m.x1) / 2, (m.y0 + m.y1) / 2) != null)
    .sort((a, b) => a.p - b.p || a.y0 - b.y0 || a.x0 - b.x0);
}

function pvUsable() {
  return !!(PG.layout && PG.layout.geom && PG.layout.images && pvPages().length);
}

function setRealPage(on) {
  PV.on = on;
  pvRefresh();
  pvBanner();
}

function pvRefresh() {
  // a new build or another file: back to the real page
  const tag = PG.layout && PG.main + '#' + PG.seq + '@' + S.path;
  if (tag && PV.built !== tag) { PV.built = tag; PV.on = true; }
  const show = PV.on && pvUsable();
  document.body.classList.toggle('realpage', show);
  const b = $('#b-mode');
  if (b) {
    b.hidden = !pvUsable();
    b.textContent = show ? 'Approximate view' : '← Real page';
    b.title = show ? 'An approximate HTML drawing of the file, for layout tools. To edit text, double-click it on the real page.' : 'Back to the compiled pages of the book';
    b.classList.toggle('primary', !show);
  }
  if (show) pvRender();
  pvBanner();
}

function pvBanner() {
  const bn = $('#pv-banner');
  if (!bn) return;
  const L = PG.layout;
  const running = PG.status && PG.status.running;
  const stale = L && (L.stale || PG.need);
  const real = document.body.classList.contains('realpage');
  bn.textContent = '';
  if (!real && pvUsable()) {
    // the approximate drawing: say so, and how to go back
    bn.hidden = false;
    bn.append(document.createTextNode('Approximate drawing (boxes and columns are not as in the PDF). '));
    const back = el('button', 'tb wide primary', 'Back to the real page');
    back.onclick = () => setRealPage(true);
    bn.append(back);
    return;
  }
  bn.hidden = !(real && (stale || running));
  bn.textContent = running ? 'Compiling the book… the page updates when it finishes.' : 'The file changed since this compilation: ▶ Compile (F5) to see it here.';
}

function pvRender() {
  const L = PG.layout;
  const view = $('#pdfview');
  const tag = PG.main + '#' + PG.seq + '@' + S.path + '@' + $('#doc').clientWidth + '@' + (PG.zoom || 0);
  if (PV.seq === tag) return;
  PV.seq = tag;
  const keep = $('#doc').scrollTop / (PV.s || 1);
  view.textContent = '';
  const avail = $('#doc').clientWidth - 40;
  const s = PG.zoom ? PG.zoom * 96 / 72 : Math.max(0.5, Math.min(1.5, avail / L.page_w));
  PV.s = s;
  if (PV.obs) PV.obs.disconnect();
  PV.obs = new IntersectionObserver(ents => {
    for (const en of ents) if (en.isIntersecting) { PV.obs.unobserve(en.target); pvDraw(en.target); }
  }, { root: $('#doc'), rootMargin: '800px 0px' });
  const imgs = pvImages();
  for (const p of pvPages()) {
    const sh = el('div', 'pv-pg');
    sh.dataset.p = p;
    sh.style.width = L.page_w * s + 'px';
    sh.style.height = L.page_h * s + 'px';
    sh.append(el('div', 'pv-n', String(p)));
    const ov = el('div', 'pv-ov');
    sh.append(ov);
    imgs.forEach((m, k) => { if (m.p === p) ov.append(pvImage(m, k, imgs)); });
    sh.addEventListener('dblclick', pvClick);
    sh.title = 'Double-click the text to edit it';
    view.append(sh);
    PV.obs.observe(sh);
  }
  $('#doc').scrollTop = keep * s;
}

async function pvDraw(sh) {
  const p = +sh.dataset.p, tag = PV.seq;
  try {
    const doc = await sharedPdf();
    const page = await doc.getPage(p);
    const vp = page.getViewport({ scale: PV.s * (window.devicePixelRatio || 1) });
    const c = document.createElement('canvas');
    c.width = vp.width; c.height = vp.height;
    c.className = 'pv-cv';
    await page.render({ canvasContext: c.getContext('2d'), viewport: vp }).promise;
    if (tag !== PV.seq) return;
    sh.prepend(c);
  } catch (_) { /* a newer build replaced it */ }
}

function pvImage(m, k, all) {
  const s = PV.s;
  const box = el('div', 'pv-img');
  Object.assign(box.style, { left: m.x0 * s + 'px', top: m.y0 * s + 'px', width: (m.x1 - m.x0) * s + 'px', height: (m.y1 - m.y0) * s + 'px' });
  // the PDF has the images (default): only the handle goes over it
  if (!PG.layout.draft) box.classList.add('frame');
  else if (RASTER.test(m.file)) {
    const img = el('img');
    img.src = `/api/img?doc=${encodeURIComponent(S.path)}&name=${encodeURIComponent(m.file)}`;
    img.draggable = false;
    img.onerror = () => img.remove();
    box.append(img);
  } else box.classList.add('frame'); // a PDF figure: its frame stays visible
  const pct = el('div', 'pv-pct');
  box.append(pct);
  const h = el('div', 'pv-handle');
  h.title = 'Drag to change the width (written in the chapter)';
  box.append(h);
  // which picture of this file it is, counting in the order of the book
  const nth = all.filter((x, i) => i < k && x.file === m.file).length;
  h.addEventListener('pointerdown', e => pvResize(e, m, box, nth));
  box.addEventListener('dblclick', e => e.stopPropagation());
  pct.textContent = Math.round((m.x1 - m.x0) / m.lw * 100) + '% of the line';
  return box;
}

function pvResize(e, m, box, nth) {
  e.preventDefault();
  e.stopPropagation();
  const s = PV.s, h = e.currentTarget;
  try { h.setPointerCapture(e.pointerId); } catch (_) { /* synthetic pointer */ }
  const w0 = m.x1 - m.x0, ratio = (m.y1 - m.y0) / w0;
  const cx = (m.x0 + m.x1) / 2;
  const sh = box.closest('.pv-pg');
  // centered on the line (as most are): it grows to both sides
  const g = PG.layout.geom, left = (m.p % 2 ? g.odd : g.even) * BP;
  const lineMid = left + m.lw / 2;
  const centered = Math.abs(cx - lineMid) < 6 || Math.abs(cx - left - (g.tw * BP) / 2) < 6;
  let w = w0;
  box.classList.add('sizing');
  const move = ev => {
    const x = (ev.clientX - sh.getBoundingClientRect().left) / s;
    w = centered ? Math.abs(x - cx) * 2 : x - m.x0;
    w = Math.max(m.lw * 0.1, Math.min(m.lw, w));
    w = Math.round(w / m.lw * 50) / 50 * m.lw;
    const x0 = centered ? cx - w / 2 : m.x0;
    Object.assign(box.style, { left: x0 * s + 'px', width: w * s + 'px', height: w * ratio * s + 'px' });
    box.querySelector('.pv-pct').textContent = Math.round(w / m.lw * 100) + '% of the line';
  };
  const up = async () => {
    h.removeEventListener('pointermove', move);
    h.removeEventListener('pointerup', up);
    box.classList.remove('sizing');
    if (Math.abs(w - w0) < 1) return;
    box.classList.add('pending');
    try {
      await commitDirty(false);
      await chain;
      const r = await api('imgwidthfile', { path: S.path, file: m.file, nth, w: Math.round(w / m.lw * 100) / 100 });
      applyState(r);
      renderDoc();
      hooks.op.forEach(f => f(r));
      toast(`Width ${Math.round(w / m.lw * 100)}% written in ${S.path}. Compiling the book…`);
      compileNow();
    } catch (err) {
      box.classList.remove('pending');
      toast(err.message, true);
      PV.seq = null; pvRender();
    }
  };
  h.addEventListener('pointermove', move);
  h.addEventListener('pointerup', up);
}

// double-click on the text: edit that passage right there, over the page
// (a plain click does nothing, so looking around never leaves the real page)
function pvClick(e) {
  const sh = e.currentTarget;
  const p = +sh.dataset.p;
  const r = sh.getBoundingClientRect();
  const x = (e.clientX - r.left) / PV.s, y = (e.clientY - r.top) / PV.s;
  const id = blockAt(p, x, y);
  if (id == null) return;
  const b = S.blocks[id];
  if (!b) return;
  if (!(['para', 'heading', 'item'].includes(b.kind) && !b.locked)) {
    // a box, table or drawing as a whole: its source, at that passage
    openSource(id);
    return;
  }
  pvEdit(sh, p, b);
}

function pvEdit(sh, p, b) {
  pvCloseEdit();
  const s = PV.s, g = PG.layout.geom;
  const rs = (PG.rects.get(b.id) || []).filter(r => r[0] === p);
  const r = rs.length ? rs.reduce((a, q) => [p, Math.min(a[1], q[1]), Math.min(a[2], q[2]), Math.max(a[3], q[3]), Math.max(a[4], q[4])]) : [p, 60, 60, 400, 80];
  const pop = el('div', 'pv-edit');
  pop.style.left = Math.max(8, r[1] * s - 14) + 'px';
  pop.style.top = (r[2] * s - 12) + 'px';
  pop.style.width = Math.max(360, (r[3] - r[1]) * s + 28) + 'px';
  pop.style.fontSize = (g.fs * BP * s).toFixed(2) + 'px';
  const blk = textBlock(b);
  blk.classList.add('pv-blk');
  blk.addEventListener('keydown', ev => {
    if (ev.key === 'Escape') { ev.preventDefault(); pvCloseEdit(); }
    else if (ev.key === 'Enter') { ev.preventDefault(); save(); }
  });
  const foot = el('div', 'pv-foot');
  foot.append(el('span', 'hint', 'Enter saves · Esc cancels · the book compiles again'));
  const ok = el('button', 'tb wide primary', 'Apply');
  const no = el('button', 'tb wide', 'Cancel');
  foot.append(no, ok);
  pop.append(blk, foot);
  pop.addEventListener('dblclick', ev => ev.stopPropagation());
  pop.addEventListener('click', ev => ev.stopPropagation());
  sh.append(pop);
  PV.edit = pop;
  no.onclick = pvCloseEdit;
  ok.onclick = () => save();
  setTimeout(() => { blk.focus(); setFlat(blk, 0); }, 0);
  async function save() {
    const inl = readBlock(blk, false);
    pvCloseEdit();
    try {
      await commitDirty(false);
      await chain;
      const res = await api('edit', { path: S.path, id: b.id, inl, structural: false });
      applyState(res);
      renderDoc();
      if (PG.need || (PG.layout && PG.layout.stale)) compileNow();
    } catch (err) { toast(err.message, true); }
  }
}

function pvCloseEdit() {
  if (PV.edit) { PV.edit.remove(); PV.edit = null; }
}

hooks.open.push(() => { PV.seq = null; document.body.classList.remove('realpage'); $('#pdfview').textContent = ''; pvRefresh(); });
hooks.state.push(() => setTimeout(pvBanner, 0));

document.addEventListener('DOMContentLoaded', () => {
  $('#b-mode').onclick = () => setRealPage(!document.body.classList.contains('realpage'));
  let rt = 0, lastW = 0;
  new ResizeObserver(() => {
    const w = $('#doc').clientWidth;
    if (Math.abs(w - lastW) < 8) return;
    lastW = w;
    clearTimeout(rt);
    rt = setTimeout(() => { if (document.body.classList.contains('realpage')) pvRender(); }, 200);
  }).observe($('#doc'));
});
