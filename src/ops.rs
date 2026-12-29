//! Layout operations on the source: moving blocks, columns
//! (side-by-side minipages), page breaks, images.
//!
//! Canonical form of a row of columns:
//!   \par\noindent
//!   \begin{minipage}[t]{0.48\linewidth}
//!   ...
//!   \end{minipage}\hfill
//!   \begin{minipage}[t]{0.48\linewidth}
//!   ...
//!   \end{minipage}\par

use crate::latex::{parse, Block, Inline};

pub type Res = Result<(String, usize), String>;

pub const GAP: f64 = 0.04;

fn is_boundary_start(blocks: &[Block], s: usize) -> bool {
    blocks.iter().any(|b| b.start == s)
}
fn is_boundary_end(blocks: &[Block], e: usize) -> bool {
    blocks.iter().any(|b| b.end == e)
}

/// "Glue" block: only whitespace, comments or layout commands (\par, \noindent, \hfill...).
fn is_glue(b: &Block) -> bool {
    match b.kind {
        "blank" => true,
        "para" => b.inl.iter().all(|n| match n {
            Inline::Text { v, .. } => v.trim().is_empty(),
            Inline::Atom { kind, .. } => kind == "layout",
            _ => false,
        }),
        _ => false,
    }
}

/// Index of the `end` that closes the `begin` at i.
pub fn matching_end(blocks: &[Block], i: usize) -> Option<usize> {
    let mut d = 0i32;
    for (k, b) in blocks.iter().enumerate().skip(i) {
        if b.kind == "begin" {
            d += 1;
        } else if b.kind == "end" {
            d -= 1;
            if d == 0 {
                return Some(k);
            }
        }
    }
    None
}

#[derive(Clone, Debug)]
pub struct Col {
    pub begin: usize,
    pub end: usize,
    pub width: f64,
    pub content: String,
}

#[derive(Clone, Debug)]
pub struct Row {
    pub start: usize,
    pub end: usize,
    pub cols: Vec<Col>,
    /// `\par\noindent\hfill` before it: the (single-column) row sits on the right
    pub right: bool,
}

pub fn width_of(begin_src: &str) -> f64 {
    // {0.48\linewidth}
    for unit in ["\\linewidth", "\\textwidth", "\\columnwidth", "\\hsize"] {
        if let Some(k) = begin_src.find(unit) {
            let before = &begin_src[..k];
            let num: String = before.chars().rev().take_while(|c| c.is_ascii_digit() || *c == '.').collect::<Vec<_>>().into_iter().rev().collect();
            return num.parse().unwrap_or(1.0);
        }
    }
    1.0
}

pub fn rows(src: &str, blocks: &[Block]) -> Vec<Row> {
    let mut out = vec![];
    let mut i = 0;
    while i < blocks.len() {
        if blocks[i].kind == "begin" && blocks[i].env == "minipage" {
            let depth = blocks[i].depth;
            let mut cols = vec![];
            let mut k = i;
            let mut last_end = i;
            loop {
                let Some(e) = matching_end(blocks, k) else { break };
                let b = &blocks[k];
                let mut inner = src[b.end..blocks[e].start].trim();
                if let Some(r) = inner.strip_prefix("\\vspace{0pt}") {
                    inner = r.trim_start();
                }
                let inner = inner.to_string();
                cols.push(Col { begin: k, end: e, width: width_of(&b.src), content: inner });
                last_end = e;
                // look for the next minipage after glue
                let mut j = e + 1;
                while j < blocks.len() && is_glue(&blocks[j]) && blocks[j].kind != "blank" {
                    j += 1;
                }
                if j < blocks.len() && blocks[j].kind == "begin" && blocks[j].env == "minipage" && blocks[j].depth == depth {
                    k = j;
                } else {
                    break;
                }
            }
            if cols.is_empty() {
                i += 1;
                continue;
            }
            // glue right before (\par\noindent) and after (\par)
            let mut start = blocks[i].start;
            let mut right = false;
            if i > 0 && blocks[i - 1].kind == "para" && is_glue(&blocks[i - 1]) {
                start = blocks[i - 1].start;
                right = blocks[i - 1].src.contains("\\hfill");
            }
            let mut end = blocks[last_end].end;
            if last_end + 1 < blocks.len() && blocks[last_end + 1].kind == "para" && is_glue(&blocks[last_end + 1]) && !src[blocks[last_end].start..blocks[last_end].end].ends_with('\n') {
                end = blocks[last_end + 1].end;
            }
            out.push(Row { start, end, cols, right });
            i = last_end + 1;
        } else {
            i += 1;
        }
    }
    out
}

fn fmt_w(w: f64) -> String {
    let s = format!("{:.2}", (w * 100.0).floor() / 100.0);
    s
}

pub fn canonical(cols: &[(f64, String)]) -> String {
    let mut s = String::from("\\par\\noindent\n");
    for (i, (w, c)) in cols.iter().enumerate() {
        // \vspace{0pt} aligns the columns at the top (without it, [t] aligns on
        // the first line, and an image pushes the neighboring column down)
        s.push_str(&format!("\\begin{{minipage}}[t]{{{}\\linewidth}}\n\\vspace{{0pt}}\n\n", fmt_w(*w)));
        let c = c.trim();
        if !c.is_empty() {
            s.push_str(c);
            s.push('\n');
        }
        s.push_str("\\end{minipage}");
        s.push_str(if i + 1 < cols.len() { "\\hfill\n" } else { "\\par\n" });
    }
    s
}

pub fn equal_widths(n: usize) -> Vec<f64> {
    let total = 1.0 - GAP * (n.saturating_sub(1)) as f64;
    vec![total / n as f64; n]
}

/// A floating figure does not work inside boxes/columns: use the fixed version.
pub fn unfloat(text: &str) -> String {
    text.replace("\\imagem{", "\\imagemH{").replace("\\imagem[", "\\imagemH[")
}

/// Stack of environments open at position pos (innermost last).
pub fn env_at(blocks: &[Block], pos: usize) -> Vec<String> {
    let mut st: Vec<String> = vec![];
    for b in blocks {
        if b.start >= pos {
            break;
        }
        if b.kind == "begin" {
            st.push(b.env.clone());
        } else if b.kind == "end" {
            st.pop();
        }
    }
    st
}

fn in_box(blocks: &[Block], pos: usize) -> bool {
    env_at(blocks, pos).iter().any(|e| e != "document")
}

/// Collapses excess blank lines around pos (at most one).
pub fn tidy(src: &str, pos: usize) -> (String, usize) {
    let b = src.as_bytes();
    let pos = pos.min(src.len());
    let mut a = pos;
    while a > 0 && matches!(b[a - 1], b' ' | b'\t' | b'\n') {
        a -= 1;
    }
    let mut z = pos;
    while z < b.len() && matches!(b[z], b' ' | b'\t' | b'\n') {
        z += 1;
    }
    let region = &src[a..z];
    let nl = region.matches('\n').count();
    let indent: String = region.rsplit('\n').next().unwrap_or("").to_string();
    let rep = if z == src.len() && a > 0 {
        "\n".to_string()
    } else if a == 0 {
        indent.clone()
    } else if nl > 2 {
        format!("\n\n{}", indent)
    } else {
        return (src.to_string(), pos);
    };
    if rep == region {
        return (src.to_string(), pos);
    }
    let new = format!("{}{}{}", &src[..a], rep, &src[z..]);
    let np = if pos >= z { pos - (z - a) + rep.len() } else if pos > a { a + rep.len().min(pos - a) } else { pos };
    (new, np)
}

fn insert_unit(src: &str, pos: usize, text: &str) -> (String, usize) {
    let before = &src[..pos];
    let prefix = if before.is_empty() || before.ends_with("\n\n") {
        ""
    } else if before.ends_with('\n') {
        "\n"
    } else {
        "\n\n"
    };
    let body = format!("{}\n", text.trim_end());
    let after = &src[pos..];
    let suffix = if after.starts_with('\n') || after.is_empty() { "" } else { "\n" };
    let new = format!("{}{}{}{}{}", before, prefix, body, suffix, after);
    (new, pos + prefix.len())
}

fn check_range(blocks: &[Block], s: usize, e: usize) -> Result<(), String> {
    if s >= e || !is_boundary_start(blocks, s) || !is_boundary_end(blocks, e) {
        return Err("invalid range (did the document change?)".into());
    }
    Ok(())
}

/// Removes empty columns and undoes rows left with a single column.
pub fn cleanup_rows(src: String) -> String {
    let mut src = src;
    for _ in 0..8 {
        let blocks = parse(&src);
        let rs = rows(&src, &blocks);
        // only touch rows left with an empty column (the author's standalone minipages stay as they are)
        let Some(r) = rs.iter().find(|r| r.cols.iter().any(|c| c.content.is_empty())) else { break };
        let keep: Vec<&Col> = r.cols.iter().filter(|c| !c.content.is_empty()).collect();
        let rep = match keep.len() {
            0 => String::new(),
            1 => format!("{}\n", keep[0].content),
            _ => {
                let sum: f64 = keep.iter().map(|c| c.width).sum();
                let total = 1.0 - GAP * (keep.len() - 1) as f64;
                canonical(&keep.iter().map(|c| (c.width / sum * total, c.content.clone())).collect::<Vec<_>>())
            }
        };
        src = format!("{}{}{}", &src[..r.start], rep, &src[r.end..]);
    }
    src
}

pub fn move_unit(src: &str, s: usize, e: usize, to: usize) -> Res {
    let blocks = parse(src);
    check_range(&blocks, s, e)?;
    if to >= s && to <= e {
        return Ok((src.to_string(), s));
    }
    if !is_boundary_start(&blocks, to) && to != src.len() {
        return Err("invalid destination".into());
    }
    let text = src[s..e].to_string();
    let removed = format!("{}{}", &src[..s], &src[e..]);
    let to2 = if to > e { to - (e - s) } else { to };
    let b2 = parse(&removed);
    let text = if in_box(&b2, to2) { unfloat(&text) } else { text };
    let (ins, caret) = insert_unit(&removed, to2, &text);
    // tidy the seam where the block was removed
    let cut = if to2 <= s { s + (ins.len() - removed.len()) } else { s };
    let (t1, _) = tidy(&ins, cut);
    let delta = t1.len() as isize - ins.len() as isize;
    let caret = if cut < caret { (caret as isize + delta).max(0) as usize } else { caret };
    let (t2, caret) = tidy(&t1, caret);
    let out = cleanup_rows(t2);
    Ok((out.clone(), caret.min(out.len())))
}

/// Puts block [s,e) next to target [ts,te). If the target is a column,
/// creates a new column in the same row.
pub fn side_by_side(src: &str, s: usize, e: usize, ts: usize, te: usize, right: bool) -> Res {
    let blocks = parse(src);
    check_range(&blocks, s, e)?;
    check_range(&blocks, ts, te)?;
    if !(e <= ts || s >= te) {
        return Err("a block cannot be placed next to itself".into());
    }
    let text = unfloat(src[s..e].trim());
    let removed = format!("{}{}", &src[..s], &src[e..]);
    let shift = |p: usize| if p >= e { p - (e - s) } else { p };
    let (ts2, te2) = (shift(ts), shift(te));
    let b2 = parse(&removed);
    // is the target a column of an existing row?
    for r in rows(&removed, &b2) {
        if let Some(ci) = r.cols.iter().position(|c| b2[c.begin].start == ts2 && b2[c.end].end <= te2 + 1 && b2[c.end].end >= te2.saturating_sub(1)) {
            let mut cols: Vec<(f64, String)> = r.cols.iter().map(|c| (c.width, c.content.clone())).collect();
            let at = if right { ci + 1 } else { ci };
            cols.insert(at, (0.0, text.clone()));
            let ws = equal_widths(cols.len());
            for (k, c) in cols.iter_mut().enumerate() {
                c.0 = ws[k];
            }
            let rep = canonical(&cols);
            let out = format!("{}{}{}", &removed[..r.start], rep, &removed[r.end..]);
            let caret = r.start;
            return Ok((cleanup_rows(out), caret));
        }
    }
    let target = unfloat(removed[ts2..te2].trim());
    let ws = equal_widths(2);
    let cols = if right { vec![(ws[0], target), (ws[1], text)] } else { vec![(ws[0], text), (ws[1], target)] };
    let mut rep = canonical(&cols);
    if !removed[te2..].starts_with('\n') && !removed[..te2].ends_with('\n') {
        rep.push('\n');
    }
    let out = format!("{}{}{}", &removed[..ts2], rep, &removed[te2..]);
    let (out, caret) = tidy(&out, ts2);
    Ok((cleanup_rows(out), caret))
}

/// Row that contains pos.
fn row_at(src: &str, pos: usize) -> Option<Row> {
    let blocks = parse(src);
    rows(src, &blocks).into_iter().find(|r| r.start <= pos && pos < r.end)
}

pub fn set_widths(src: &str, pos: usize, widths: &[f64]) -> Res {
    let r = row_at(src, pos).ok_or("columns not found")?;
    if widths.len() != r.cols.len() {
        return Err("the number of columns changed".into());
    }
    let cols: Vec<(f64, String)> = r.cols.iter().zip(widths).map(|(c, w)| (w.clamp(0.05, 1.0), c.content.clone())).collect();
    let rep = canonical_row(&cols, r.right);
    Ok((format!("{}{}{}", &src[..r.start], rep, &src[r.end..]), r.start))
}

/// Like `canonical`; a single-column row can sit on the right (\hfill before it).
pub fn canonical_row(cols: &[(f64, String)], right: bool) -> String {
    let s = canonical(cols);
    if right && cols.len() == 1 {
        s.replacen("\\par\\noindent\n", "\\par\\noindent\\hfill\n", 1)
    } else {
        s
    }
}

/// Replaces the optional width of the first image macro in the text: \imagemH[0.5]{ -> \imagemH[w]{.
fn set_img_opt(text: &str, name: &str, w: f64) -> String {
    let v = { let s = format!("{:.2}", w); s.trim_end_matches('0').trim_end_matches('.').to_string() };
    let with = format!("{}[", name);
    if let Some(k) = text.find(&with) {
        if let Some(e) = text[k + with.len()..].find(']') {
            return format!("{}{}{}{}", &text[..k + with.len()], v, "", &text[k + with.len() + e..]);
        }
    }
    let bare = format!("{}{{", name);
    if let Some(k) = text.find(&bare) {
        return format!("{}{}[{}]{}", &text[..k], name, v, &text[k + name.len()..]);
    }
    text.to_string()
}

fn img_opt(text: &str, name: &str) -> Option<f64> {
    let with = format!("{}[", name);
    let k = text.find(&with)?;
    let e = text[k + with.len()..].find(']')?;
    text[k + with.len()..k + with.len() + e].trim().parse().ok()
}

/// Image on the left, center or right. Left/right: the image goes into a
/// minipage of its own width (`\hfill` before it, if on the right) and fills
/// the whole minipage. Center: it goes back to being a lone (centered) image.
/// `fixed` is the fixed image macro (\imagemH), `default` the default width.
pub fn img_align(src: &str, s: usize, e: usize, side: &str, name: &str, fixed: &str, default: f64) -> Res {
    let blocks = parse(src);
    check_range(&blocks, s, e)?;
    let row = rows(src, &blocks).into_iter().find(|r| r.start == s && r.cols.len() == 1);
    let (w, content) = match &row {
        Some(r) => (r.cols[0].width, r.cols[0].content.clone()),
        None => {
            let t = src[s..e].trim().to_string();
            let w = img_opt(&t, name).unwrap_or(default);
            (w, t)
        }
    };
    let rep = if side == "center" {
        format!("{}\n", set_img_opt(&content, fixed, w))
    } else {
        let inner = set_img_opt(&unfloat(&content), fixed, 1.0);
        canonical_row(&[(w, inner)], side == "right")
    };
    let mut rep = rep;
    if !src[e..].starts_with('\n') && !rep.ends_with('\n') {
        rep.push('\n');
    }
    Ok((format!("{}{}{}", &src[..s], rep, &src[e..]), s))
}

pub fn unrow(src: &str, pos: usize) -> Res {
    let r = row_at(src, pos).ok_or("columns not found")?;
    let body: Vec<String> = r.cols.iter().filter(|c| !c.content.is_empty()).map(|c| c.content.clone()).collect();
    let rep = format!("{}\n", body.join("\n\n"));
    let out = format!("{}{}{}", &src[..r.start], rep, &src[r.end..]);
    let (out, c) = tidy(&out, r.start + rep.len());
    let _ = c;
    Ok((out, r.start))
}

pub fn add_column(src: &str, pos: usize) -> Res {
    let r = row_at(src, pos).ok_or("columns not found")?;
    let mut cols: Vec<(f64, String)> = r.cols.iter().map(|c| (0.0, c.content.clone())).collect();
    cols.push((0.0, "New column text.".into()));
    let ws = equal_widths(cols.len());
    for (k, c) in cols.iter_mut().enumerate() {
        c.0 = ws[k];
    }
    let rep = canonical(&cols);
    let out = format!("{}{}{}", &src[..r.start], rep, &src[r.end..]);
    let caret = r.start + rep.rfind("New column text.").unwrap_or(0);
    Ok((out, caret))
}

pub fn page_break(src: &str, pos: usize, cmd: &str) -> Res {
    let blocks = parse(src);
    if !is_boundary_start(&blocks, pos) {
        return Err("invalid position".into());
    }
    let line = format!("\\{}\n", cmd);
    let prefix = if pos == 0 || src[..pos].ends_with('\n') { "" } else { "\n" };
    Ok((format!("{}{}{}{}", &src[..pos], prefix, line, &src[pos..]), pos + prefix.len() + line.len()))
}

pub fn delete_unit(src: &str, s: usize, e: usize) -> Res {
    let blocks = parse(src);
    check_range(&blocks, s, e)?;
    let out = format!("{}{}", &src[..s], &src[e..]);
    let (out, c) = tidy(&out, s);
    Ok((cleanup_rows(out), c))
}

pub fn duplicate_unit(src: &str, s: usize, e: usize) -> Res {
    let blocks = parse(src);
    check_range(&blocks, s, e)?;
    let text = src[s..e].to_string();
    let (out, c) = insert_unit(src, e, &text);
    Ok((out, c))
}

/// Makes the definition \newcommand{\name}[N]{...} accept the width as an
/// optional argument: [N+1][default]. Returns the file's new source.
pub fn add_width_option(src: &str, name: &str) -> Result<String, String> {
    let head = format!("\\newcommand{{\\{}}}[", name);
    let a = src.find(&head).ok_or_else(|| format!("definition of \\{} not found", name))?;
    let after = &src[a + head.len()..];
    let close = after.find(']').ok_or("unexpected definition")?;
    let n: u32 = after[..close].trim().parse().map_err(|_| "unexpected definition".to_string())?;
    let rest = &after[close + 1..];
    if rest.starts_with('[') {
        return Ok(src.to_string()); // already has an optional argument
    }
    let body_start = a + head.len() + close + 1;
    let p = crate::latex::P::new(src);
    if !src[body_start..].starts_with('{') {
        return Err("unexpected definition".into());
    }
    let body_end = p.match_brace(body_start, src.len()).ok_or("unterminated definition")?;
    let body = &src[body_start..body_end];
    // current width: first "X\linewidth" in the body
    let k = body.find("\\linewidth").ok_or("the macro does not use \\linewidth")?;
    let num: String = body[..k].chars().rev().take_while(|c| c.is_ascii_digit() || *c == '.').collect::<Vec<_>>().into_iter().rev().collect();
    let default = if num.is_empty() { "1".to_string() } else { num.clone() };
    let mut nb = body.to_string();
    for i in (1..=n).rev() {
        nb = nb.replace(&format!("#{}", i), &format!("#{}", i + 1));
    }
    let pat = format!("{}\\linewidth", num);
    nb = nb.replace(&pat, "#1\\linewidth");
    Ok(format!("{}\\newcommand{{\\{}}}[{}][{}]{}{}", &src[..a], name, n + 1, default, nb, &src[body_end..]))
}

pub const SIZES: &[&str] = &["tiny", "scriptsize", "footnotesize", "small", "normalsize", "large", "Large", "LARGE"];
pub const ALIGNS: &[&str] = &["raggedright", "centering", "raggedleft"];

/// Strips the \begin{small}...\end{small} / \begin{centering}... layers that
/// wrap the whole text. Returns (layers from outside in, core).
fn layers(text: &str) -> (Vec<String>, String) {
    let mut envs = vec![];
    let mut t = text.trim().to_string();
    loop {
        let bs = parse(&t);
        let idx: Vec<usize> = (0..bs.len()).filter(|&k| bs[k].kind != "blank").collect();
        let (Some(&f), Some(&l)) = (idx.first(), idx.last()) else { break };
        let b = &bs[f];
        if b.kind != "begin" || !(SIZES.contains(&b.env.as_str()) || ALIGNS.contains(&b.env.as_str())) || matching_end(&bs, f) != Some(l) {
            break;
        }
        envs.push(b.env.clone());
        t = t[b.end..bs[l].start].trim().to_string();
    }
    (envs, t)
}

fn wrap_layers(envs: &[String], inner: &str) -> String {
    let mut s = inner.trim().to_string();
    for e in envs.iter().rev() {
        s = format!("\\begin{{{e}}}\n{s}\n\n\\end{{{e}}}");
    }
    s
}

/// Font size ("size") or alignment ("align") of a whole block.
/// "normalsize" / "justify" remove the layer.
pub fn set_decl(src: &str, s: usize, e: usize, kind: &str, value: &str) -> Res {
    let blocks = parse(src);
    check_range(&blocks, s, e)?;
    let set: &[&str] = if kind == "size" { SIZES } else { ALIGNS };
    if !set.contains(&value) && value != "justify" {
        return Err("invalid value".into());
    }
    // the block is already inside its own \begin{small}/\begin{centering}: use
    // the whole wrapper (otherwise the layers pile up one inside the other)
    let (mut s, mut e) = (s, e);
    loop {
        let prev = blocks.iter().rposition(|b| b.end <= s && b.kind != "blank");
        let next = blocks.iter().position(|b| b.start >= e && b.kind != "blank");
        let (Some(p), Some(n)) = (prev, next) else { break };
        let (bp, bn) = (&blocks[p], &blocks[n]);
        let decl = |x: &str| SIZES.contains(&x) || ALIGNS.contains(&x);
        if bp.kind == "begin" && decl(&bp.env) && bn.kind == "end" && bn.env == bp.env && matching_end(&blocks, p) == Some(n) {
            s = bp.start;
            e = bn.end;
        } else {
            break;
        }
    }
    let (mut envs, inner) = layers(&src[s..e]);
    envs.retain(|x| !set.contains(&x.as_str()));
    let keep = !(value == "normalsize" || value == "justify");
    if keep {
        // alignment outside, size inside
        if kind == "align" {
            envs.insert(0, value.to_string());
        } else {
            envs.push(value.to_string());
        }
    }
    let mut text = wrap_layers(&envs, &inner);
    if src[s..e].ends_with('\n') {
        text.push('\n');
    }
    let out = format!("{}{}{}", &src[..s], text, &src[e..]);
    Ok((out, s))
}

/// Height of a \vspace{...} in lines (\baselineskip); None if it is not one.
pub fn vspace_lines(t: &str) -> Option<f64> {
    let t = t.trim();
    let r = t.strip_prefix("\\vspace*{").or_else(|| t.strip_prefix("\\vspace{"))?.strip_suffix('}')?;
    let r = r.trim();
    let num = r.strip_suffix("\\baselineskip")?.trim();
    if num.is_empty() {
        return Some(1.0);
    }
    num.parse().ok()
}

fn fmt_lines(l: f64) -> String {
    let v = (l * 100.0).round() / 100.0;
    let s = format!("{}", v);
    if s == "1" { String::new() } else { s }
}

/// Vertical space before or after block [s,e), in lines. 0 removes it.
pub fn set_vspace(src: &str, s: usize, e: usize, side: &str, lines: f64) -> Res {
    let blocks = parse(src);
    check_range(&blocks, s, e)?;
    let neighbor = if side == "before" {
        blocks.iter().rev().filter(|b| b.end <= s).find(|b| b.kind != "blank")
    } else {
        blocks.iter().filter(|b| b.start >= e).find(|b| b.kind != "blank")
    };
    let text = format!("\\vspace{{{}\\baselineskip}}", fmt_lines(lines));
    let zero = lines.abs() < 0.01;
    if let Some(n) = neighbor.filter(|n| n.kind == "para" && vspace_lines(&n.src).is_some()) {
        let (a, z) = (n.start, n.end);
        let rep = if zero { String::new() } else { format!("{}\n", text) };
        let out = format!("{}{}{}", &src[..a], rep, &src[z..]);
        let (out, c) = tidy(&out, a);
        // the caret goes to the space (or, if it was removed, to the block)
        let caret = if !zero { a } else if side == "before" { c } else { s };
        return Ok((out.clone(), caret.min(out.len())));
    }
    if zero {
        return Ok((src.to_string(), s));
    }
    let at = if side == "before" { s } else { e };
    let (out, c) = insert_unit(src, at, &text);
    Ok((out, c))
}

/// Block width: turns it into a single-column "row" (minipage). 1 undoes it.
pub fn block_width(src: &str, s: usize, e: usize, w: f64) -> Res {
    let blocks = parse(src);
    check_range(&blocks, s, e)?;
    let w = w.clamp(0.1, 1.0);
    if let Some(r) = rows(src, &blocks).into_iter().find(|r| r.start == s && r.cols.len() == 1) {
        if w > 0.995 {
            return unrow(src, r.start);
        }
        return set_widths(src, r.start, &[w]);
    }
    if w > 0.995 {
        return Ok((src.to_string(), s));
    }
    let text = unfloat(src[s..e].trim());
    let rep = canonical(&[(w, text)]);
    let out = format!("{}{}{}", &src[..s], rep, &src[e..]);
    Ok((out, s))
}

/// Reverses the column order of a row (image on the left <-> on the right).
pub fn swap_cols(src: &str, pos: usize) -> Res {
    let r = row_at(src, pos).ok_or("columns not found")?;
    let cols: Vec<(f64, String)> = r.cols.iter().rev().map(|c| (c.width, c.content.clone())).collect();
    let rep = canonical(&cols);
    Ok((format!("{}{}{}", &src[..r.start], rep, &src[r.end..]), r.start))
}

/// Sets the width of the `nth` (0-based) `\includegraphics` of `file` in
/// `src` to `w`\linewidth. Size keys (width, height, totalheight, scale) are
/// replaced by the new width, so the image comes out exactly that wide; the
/// other keys (keepaspectratio, angle, trim...) stay as they were.
pub fn set_graphic_width(src: &str, file: &str, nth: usize, w: f64) -> Result<String, String> {
    let p = crate::latex::P::new(src);
    let mut seen = 0;
    let mut from = 0;
    while let Some(k) = src[from..].find("\\includegraphics") {
        let a = from + k;
        let mut j = a + "\\includegraphics".len();
        from = j;
        if src[j..].starts_with(|c: char| c.is_ascii_alphabetic()) {
            continue; // \includegraphicsx or similar
        }
        if src[j..].starts_with('*') {
            j += 1;
        }
        let (opts, oa, ob) = if src[j..].starts_with('[') {
            let e = j + src[j..].find(']').ok_or("unterminated options")?;
            (&src[j + 1..e], j, e + 1)
        } else {
            ("", j, j)
        };
        let fa = src[ob..].len() - src[ob..].trim_start().len() + ob;
        if !src[fa..].starts_with('{') {
            continue;
        }
        let fe = p.match_brace(fa, src.len()).ok_or("unterminated file name")?;
        let name = src[fa + 1..fe - 1].trim();
        let same = |x: &str| x.trim_end_matches(".png").trim_end_matches(".jpg").trim_end_matches(".pdf").to_string();
        if same(name) != same(file) {
            continue;
        }
        if seen < nth {
            seen += 1;
            continue;
        }
        let num = format!("{:.2}", w.clamp(0.05, 1.0));
        let num = num.trim_end_matches('0').trim_end_matches('.');
        let num = num.strip_prefix('0').unwrap_or(num);
        let mut keys = vec![format!("width={}\\linewidth", num)];
        for kv in opts.split(',').map(str::trim).filter(|x| !x.is_empty()) {
            let key = kv.split('=').next().unwrap_or("").trim();
            if !["width", "height", "totalheight", "scale"].contains(&key) {
                keys.push(kv.to_string());
            }
        }
        return Ok(format!("{}[{}]{}", &src[..oa], keys.join(","), &src[ob..]));
    }
    Err(format!("image {} not found in the block", file))
}

/// An image macro of the preamble, as img_macros describes it.
pub struct ImgMacro {
    pub name: String,
    /// file built by the macro, "imagens/#2.png"; None = the argument itself
    pub path: Option<String>,
    /// which mandatory argument is the file
    pub id: usize,
    pub nargs: usize,
    /// accepts the width as an optional first argument
    pub opt: bool,
}

fn same_file(a: &str, b: &str) -> bool {
    let n = |x: &str| {
        let x = x.trim().trim_start_matches("./");
        let x = x.rsplit_once('.').filter(|(_, e)| ["png", "jpg", "jpeg", "pdf", "eps", "webp"].contains(&e.to_ascii_lowercase().as_str())).map_or(x, |(s, _)| s);
        x.to_string()
    };
    n(a) == n(b)
}

/// Sets the width of the `nth` (0-based, in source order) picture of `file`
/// in the whole source: a plain \includegraphics gets `width=`, an image
/// macro gets its optional argument (`\imagem[0.6]{...}`).
pub fn set_image_width(src: &str, file: &str, nth: usize, w: f64, macros: &[ImgMacro]) -> Result<String, String> {
    let p = crate::latex::P::new(src);
    let num = {
        let t = format!("{:.2}", w.clamp(0.05, 1.0));
        let t = t.trim_end_matches('0').trim_end_matches('.').to_string();
        t.strip_prefix('0').map(String::from).unwrap_or(t)
    };
    // (start of the command, kind): kind None = \includegraphics, Some(i) = macros[i]
    let mut hits: Vec<(usize, usize, Option<usize>)> = vec![];
    let b = src.as_bytes();
    let mut i = 0;
    while let Some(k) = src[i..].find('\\') {
        let a = i + k;
        let name: String = src[a + 1..].chars().take_while(|c| c.is_ascii_alphabetic()).collect();
        i = a + 1 + name.len().max(1);
        if name.is_empty() {
            continue;
        }
        // a comment line doesn't print
        let ls = src[..a].rfind('\n').map_or(0, |x| x + 1);
        if (ls..a).any(|j| b[j] == b'%' && (j == 0 || b[j - 1] != b'\\')) {
            continue;
        }
        let mi = macros.iter().position(|m| m.name == name);
        if name != "includegraphics" && mi.is_none() {
            continue;
        }
        let mut j = a + 1 + name.len();
        if src[j..].starts_with('*') {
            j += 1;
        }
        let ws = |mut j: usize| {
            while j < src.len() && matches!(b[j], b' ' | b'\n' | b'\t') {
                j += 1;
            }
            j
        };
        let mut opt_end = None;
        let k = ws(j);
        if src[k..].starts_with('[') {
            let Some(e) = src[k..].find(']') else { continue };
            opt_end = Some(k + e + 1);
            j = k + e + 1;
        }
        let mut args = vec![];
        let total = match mi {
            Some(m) => macros[m].nargs - usize::from(macros[m].opt),
            None => 1,
        };
        for _ in 0..total {
            let k = ws(j);
            if !src[k..].starts_with('{') {
                break;
            }
            let Some(e) = p.match_brace(k, src.len()) else { break };
            args.push(src[k + 1..e - 1].to_string());
            j = e;
        }
        let built = match mi {
            None => args.first().cloned(),
            Some(m) => {
                let mm = &macros[m];
                args.get(mm.id).map(|arg| match &mm.path {
                    Some(t) => {
                        let mut out = String::new();
                        let mut cs = t.chars().peekable();
                        while let Some(c) = cs.next() {
                            if c == '#' && cs.peek().map_or(false, |d| d.is_ascii_digit()) {
                                cs.next();
                                out.push_str(arg.trim());
                            } else {
                                out.push(c);
                            }
                        }
                        out
                    }
                    None => arg.trim().to_string(),
                })
            }
        };
        if built.map_or(false, |f| same_file(&f, file)) {
            hits.push((a, opt_end.unwrap_or(0), mi));
        }
        let _ = opt_end;
    }
    let Some(&(a, opt_end, mi)) = hits.get(nth).or_else(|| hits.last().filter(|_| hits.len() == 1)) else {
        return Err(format!("não achei a imagem {} no arquivo", file));
    };
    match mi {
        None => {
            // the whole \includegraphics...{file}: set_graphic_width on it
            let end = {
                let s2 = &src[a..];
                let o = s2.find('{').ok_or("unexpected")?;
                a + p.match_brace(a + o, src.len()).ok_or("unexpected")? - a
            };
            let part = set_graphic_width(&src[a..end], file, 0, w)?;
            Ok(format!("{}{}{}", &src[..a], part, &src[end..]))
        }
        Some(m) => {
            let mm = &macros[m];
            if !mm.opt {
                return Err(format!("\\{} não aceita largura opcional", mm.name));
            }
            let after = a + 1 + mm.name.len();
            if opt_end > 0 {
                let o = after + src[after..].find('[').ok_or("unexpected")?;
                Ok(format!("{}[{}]{}", &src[..o], num, &src[opt_end..]))
            } else {
                Ok(format!("{}[{}]{}", &src[..after], num, &src[after..]))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn image_width_by_file() {
        let im = vec![ImgMacro { name: "imagem".into(), path: Some("imagens/#2.png".into()), id: 0, nargs: 4, opt: true }];
        let s = "\\imagem{a}{d}{c}\n% \\imagem{b}{x}{y}\n\\imagem[0.5]{b}{d}{c}\n\\includegraphics[height=3cm]{imagens/b.png}\n";
        assert_eq!(set_image_width(s, "imagens/a.png", 0, 0.6, &im).unwrap(), s.replacen("\\imagem{a}", "\\imagem[.6]{a}", 1));
        assert_eq!(set_image_width(s, "imagens/b.png", 0, 0.7, &im).unwrap(), s.replacen("\\imagem[0.5]{b}", "\\imagem[.7]{b}", 1));
        assert_eq!(set_image_width(s, "imagens/b", 1, 0.4, &im).unwrap(), s.replacen("[height=3cm]", "[width=.4\\linewidth]", 1));
        assert!(set_image_width(s, "imagens/zz.png", 0, 0.4, &im).is_err());
    }

    #[test]
    fn graphic_width() {
        let s = "\\noindent\\makebox[\\linewidth][c]{\\includegraphics[width=.69\\linewidth,height=.32\\textheight,keepaspectratio]{imagens/a.png}}\\par\n";
        assert_eq!(
            set_graphic_width(s, "imagens/a.png", 0, 0.5).unwrap(),
            "\\noindent\\makebox[\\linewidth][c]{\\includegraphics[width=.5\\linewidth,keepaspectratio]{imagens/a.png}}\\par\n"
        );
        assert_eq!(set_graphic_width("\\includegraphics{x}", "x", 0, 1.0).unwrap(), "\\includegraphics[width=1\\linewidth]{x}");
        assert_eq!(set_graphic_width("\\includegraphics[scale=.5]{x} \\includegraphics{x}", "x", 1, 0.333).unwrap(), "\\includegraphics[scale=.5]{x} \\includegraphics[width=.33\\linewidth]{x}");
        assert!(set_graphic_width("\\includegraphics{x}", "y", 0, 0.5).is_err());
    }

    use super::*;

    #[test]
    fn move_and_columns() {
        let s = "A um.\n\nB dois.\n\nC tres.\n";
        let b = parse(s);
        let paras: Vec<&Block> = b.iter().filter(|x| x.kind == "para").collect();
        let (out, _) = move_unit(s, paras[2].start, paras[2].end, paras[0].start).unwrap();
        assert_eq!(out, "C tres.\n\nA um.\n\nB dois.\n");
        let b = parse(&out);
        let p: Vec<&Block> = b.iter().filter(|x| x.kind == "para").collect();
        let (row, _) = side_by_side(&out, p[1].start, p[1].end, p[0].start, p[0].end, true).unwrap();
        assert!(row.contains("\\begin{minipage}[t]{0.48\\linewidth}\n\\vspace{0pt}\n\nC tres.\n\\end{minipage}\\hfill\n\\begin{minipage}[t]{0.48\\linewidth}\n\\vspace{0pt}\n\nA um.\n\\end{minipage}\\par\n"), "{}", row);
        // the row is read back with the same content
        let rb0 = parse(&row);
        let r0 = &rows(&row, &rb0)[0];
        assert_eq!(r0.cols[0].content, "C tres.");
        assert_eq!(r0.cols[1].content, "A um.");
        let rb = parse(&row);
        let rs = rows(&row, &rb);
        assert_eq!(rs.len(), 1);
        assert_eq!(rs[0].cols.len(), 2);
        let (un, _) = unrow(&row, rs[0].start).unwrap();
        assert_eq!(un, "C tres.\n\nA um.\n\nB dois.\n");
    }

    #[test]
    fn decl_space_width() {
        let s = "A um.\n\nB dois.\n";
        let b = parse(s);
        let p: Vec<&Block> = b.iter().filter(|x| x.kind == "para").collect();
        let (o, _) = set_decl(s, p[0].start, p[0].end, "size", "small").unwrap();
        assert_eq!(o, "\\begin{small}\nA um.\n\n\\end{small}\n\nB dois.\n");
        let ob = parse(&o);
        let (o2, _) = set_decl(&o, ob[0].start, ob.iter().find(|x| x.kind == "end").unwrap().end, "align", "centering").unwrap();
        assert_eq!(o2, "\\begin{centering}\n\\begin{small}\nA um.\n\n\\end{small}\n\n\\end{centering}\n\nB dois.\n");
        // again, but via the inner paragraph: replaces, does not nest
        let ob = parse(&o2);
        let inner = ob.iter().find(|x| x.kind == "para").unwrap();
        let (o2b, _) = set_decl(&o2, inner.start, inner.end, "align", "raggedleft").unwrap();
        assert_eq!(o2b, "\\begin{raggedleft}\n\\begin{small}\nA um.\n\n\\end{small}\n\n\\end{raggedleft}\n\nB dois.\n");
        let ob = parse(&o2);
        let last_end = ob.iter().rposition(|x| x.kind == "end").unwrap();
        let (o3, _) = set_decl(&o2, 0, ob[last_end].end, "size", "normalsize").unwrap();
        assert_eq!(o3, "\\begin{centering}\nA um.\n\n\\end{centering}\n\nB dois.\n");
        // space after the first paragraph
        let (v, _) = set_vspace(s, p[0].start, p[0].end, "after", 1.0).unwrap();
        assert_eq!(v, "A um.\n\n\\vspace{\\baselineskip}\n\nB dois.\n");
        let vb = parse(&v);
        let q: Vec<&Block> = vb.iter().filter(|x| x.kind == "para").collect();
        let (v2, _) = set_vspace(&v, q[0].start, q[0].end, "after", 2.5).unwrap();
        assert_eq!(v2, "A um.\n\n\\vspace{2.5\\baselineskip}\n\nB dois.\n");
        let vb = parse(&v2);
        let q: Vec<&Block> = vb.iter().filter(|x| x.kind == "para").collect();
        let (v3, _) = set_vspace(&v2, q[2].start, q[2].end, "before", 0.0).unwrap();
        assert_eq!(v3, s);
        // block width
        let (w, _) = block_width(s, p[1].start, p[1].end, 0.6).unwrap();
        assert!(w.contains("\\begin{minipage}[t]{0.60\\linewidth}\n\\vspace{0pt}\n\nB dois.\n\\end{minipage}\\par\n"), "{}", w);
        let wb = parse(&w);
        let r = &rows(&w, &wb)[0];
        let (w2, _) = block_width(&w, r.start, r.end, 1.0).unwrap();
        assert_eq!(w2, s);
    }

    #[test]
    fn image_align() {
        let s = "A um.\n\n\\imagem[0.5]{x}{d}{c}\n\nB dois.\n";
        let b = parse(s);
        let p: Vec<&Block> = b.iter().filter(|x| x.kind == "para").collect();
        let (r, _) = img_align(s, p[1].start, p[1].end, "right", "\\imagem", "\\imagemH", 0.92).unwrap();
        assert!(r.contains("\\par\\noindent\\hfill\n\\begin{minipage}[t]{0.50\\linewidth}\n\\vspace{0pt}\n\n\\imagemH[1]{x}{d}{c}\n\\end{minipage}\\par\n"), "{}", r);
        // width changes and it stays on the right
        let rb = parse(&r);
        let row = &rows(&r, &rb)[0];
        assert!(row.right);
        let (r2, _) = set_widths(&r, row.start, &[0.4]).unwrap();
        assert!(r2.contains("\\par\\noindent\\hfill\n\\begin{minipage}[t]{0.40\\linewidth}"), "{}", r2);
        // back to the center
        let rb = parse(&r2);
        let row = &rows(&r2, &rb)[0];
        let (r3, _) = img_align(&r2, row.start, row.end, "center", "\\imagemH", "\\imagemH", 0.92).unwrap();
        assert_eq!(r3, "A um.\n\n\\imagemH[0.4]{x}{d}{c}\n\nB dois.\n");
    }

    #[test]
    fn width_option() {
        let s = "\\newcommand{\\imagem}[3]{%\n\\includegraphics[width=0.92\\linewidth]{imagens/#1.png}\\caption{#3}}\n";
        let o = add_width_option(s, "imagem").unwrap();
        assert_eq!(o, "\\newcommand{\\imagem}[4][0.92]{%\n\\includegraphics[width=#1\\linewidth]{imagens/#2.png}\\caption{#4}}\n");
    }
}
