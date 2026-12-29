//! Reads \definecolor and \newtcolorbox from the neighboring .tex files so the
//! editor boxes get the same colors and titles as the PDF.

use crate::latex::{flat_text, parse_fragment, P};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::Path;

fn base_colors() -> HashMap<String, (f64, f64, f64)> {
    let mut m = HashMap::new();
    for (n, c) in [
        ("red", (1.0, 0.0, 0.0)),
        ("green", (0.0, 1.0, 0.0)),
        ("blue", (0.0, 0.0, 1.0)),
        ("black", (0.0, 0.0, 0.0)),
        ("white", (1.0, 1.0, 1.0)),
        ("gray", (0.5, 0.5, 0.5)),
        ("lightgray", (0.75, 0.75, 0.75)),
        ("darkgray", (0.25, 0.25, 0.25)),
        ("orange", (1.0, 0.5, 0.0)),
        ("yellow", (1.0, 1.0, 0.0)),
        ("cyan", (0.0, 1.0, 1.0)),
        ("magenta", (1.0, 0.0, 1.0)),
        ("brown", (0.75, 0.5, 0.25)),
        ("purple", (0.75, 0.0, 0.25)),
        ("teal", (0.0, 0.5, 0.5)),
        ("violet", (0.5, 0.0, 0.5)),
        ("olive", (0.5, 0.5, 0.0)),
        ("lime", (0.75, 1.0, 0.0)),
        ("pink", (1.0, 0.75, 0.75)),
    ] {
        m.insert(n.to_string(), c);
    }
    m
}

fn eval(expr: &str, colors: &HashMap<String, (f64, f64, f64)>) -> Option<(f64, f64, f64)> {
    let parts: Vec<&str> = expr.trim().split('!').map(|s| s.trim()).collect();
    let mut cur = *colors.get(parts[0])?;
    let mut k = 1;
    while k < parts.len() {
        let pct: f64 = parts[k].parse().ok()?;
        let other = if k + 1 < parts.len() { *colors.get(parts[k + 1])? } else { (1.0, 1.0, 1.0) };
        let t = pct / 100.0;
        cur = (cur.0 * t + other.0 * (1.0 - t), cur.1 * t + other.1 * (1.0 - t), cur.2 * t + other.2 * (1.0 - t));
        k += 2;
    }
    Some(cur)
}

/// "0.8pt", "2mm", "0pt" -> pt
fn length_pt(v: &str) -> Option<f64> {
    let v = strip_braces(v).trim();
    let num: String = v.chars().take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-').collect();
    let x: f64 = num.parse().ok()?;
    let unit = v[num.len()..].trim();
    let f = match unit {
        "pt" => 1.0,
        "mm" => 2.84528,
        "cm" => 28.4528,
        "bp" => 1.00375,
        "in" => 72.27,
        "em" => 10.95,
        "ex" => 4.71,
        "" if x == 0.0 => 1.0,
        _ => return None,
    };
    Some(x * f)
}

fn hex(c: (f64, f64, f64)) -> String {
    let f = |x: f64| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", f(c.0), f(c.1), f(c.2))
}

fn split_top(s: &str) -> Vec<String> {
    // a % comment goes up to the end of its line
    let s: String = s.split_inclusive('\n').map(|l| match l.char_indices().find(|&(i, c)| c == '%' && !l[..i].ends_with('\\')) {
        Some((i, _)) => &l[..i],
        None => l,
    }).collect();
    let mut out = vec![];
    let mut d = 0;
    let mut cur = String::new();
    for ch in s.chars() {
        match ch {
            '{' => d += 1,
            '}' => d -= 1,
            ',' if d == 0 => {
                out.push(std::mem::take(&mut cur));
                continue;
            }
            _ => {}
        }
        cur.push(ch);
    }
    out.push(cur);
    out
}

/// Contents of the `[...]` that opens `s`, minding braces.
fn bracket(s: &str) -> Option<&str> {
    let s = s.strip_prefix('[')?;
    let mut d = 0;
    for (i, c) in s.char_indices() {
        match c {
            '{' => d += 1,
            '}' => d -= 1,
            ']' if d == 0 => return Some(&s[..i]),
            _ => {}
        }
    }
    None
}

fn strip_braces(s: &str) -> &str {
    let t = s.trim();
    if t.starts_with('{') && t.ends_with('}') {
        &t[1..t.len() - 1]
    } else {
        t
    }
}

/// List of (name, args) for each occurrence of \cmd in the text.
fn find_cmds<'a>(src: &'a str, cmd: &str) -> Vec<Vec<(bool, &'a str)>> {
    let p = P::new(src);
    let pat = format!("\\{}", cmd);
    let mut out = vec![];
    let mut from = 0;
    while let Some(k) = src[from..].find(&pat) {
        let a = from + k;
        let j = a + pat.len();
        from = j;
        if src[j..].starts_with(|c: char| c.is_ascii_alphabetic()) {
            continue;
        }
        // reuse the parser's argument reader
        let args = read_args_pub(&p, src, j);
        out.push(args);
    }
    out
}

fn read_args_pub<'a>(p: &P, src: &'a str, mut j: usize) -> Vec<(bool, &'a str)> {
    let b = src.as_bytes();
    let mut out = vec![];
    while j < b.len() && out.len() < 6 {
        while j < b.len() && matches!(b[j], b' ' | b'\n' | b'\r' | b'\t') && out.len() > 0 && b.get(j + 1).map_or(false, |c| *c == b'{') {
            j += 1;
        }
        if b.get(j) == Some(&b'{') {
            match p.match_brace(j, b.len()) {
                Some(k) => {
                    out.push((false, &src[j + 1..k - 1]));
                    j = k;
                }
                None => break,
            }
        } else if b.get(j) == Some(&b'[') {
            match src[j..].find(']') {
                Some(k) => {
                    out.push((true, &src[j + 1..j + k]));
                    j = j + k + 1;
                }
                None => break,
            }
        } else {
            break;
        }
    }
    out
}

/// Preamble text to use when the document has no main file: the .tex files in
/// its folder and the folders above it, up to the root.
pub fn gather(doc: &Path, root: &Path) -> String {
    // .tex files in the document's directory and its ancestors up to the root
    let mut dirs = vec![];
    let mut d = doc.parent().map(|p| p.to_path_buf());
    while let Some(x) = d {
        dirs.push(x.clone());
        if x == root || !x.starts_with(root) {
            break;
        }
        d = x.parent().map(|p| p.to_path_buf());
    }
    let mut text = String::new();
    for dir in dirs.iter().rev() {
        if let Ok(rd) = std::fs::read_dir(dir) {
            let mut files: Vec<_> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().map_or(false, |e| e == "tex" || e == "sty")).collect();
            files.sort();
            for f in files {
                if let Ok(t) = std::fs::read_to_string(&f) {
                    if t.contains("\\newtcolorbox") || t.contains("\\definecolor") || t.contains("\\newenvironment") {
                        text.push_str(&t.replace("\r\n", "\n"));
                        text.push('\n');
                    }
                }
            }
        }
    }
    text
}

/// Every macro definition in the text: name -> number of arguments, default
/// of the optional one and body. The last definition wins, as in TeX.
fn defs(text: &str) -> Value {
    let p = P::new(text);
    let mut out = Map::new();
    for cmd in ["newcommand", "providecommand", "DeclareRobustCommand", "NewDocumentCommand", "DeclareDocumentCommand", "renewcommand", "RenewDocumentCommand"] {
        let pat = format!("\\{}", cmd);
        let xparse = cmd.ends_with("DocumentCommand");
        let mut from = 0;
        while let Some(k) = text[from..].find(&pat) {
            let mut j = from + k + pat.len();
            from = j;
            let ws = |mut j: usize| {
                while text[j..].starts_with([' ', '\n', '\t']) {
                    j += 1;
                }
                j
            };
            if text[j..].starts_with('*') {
                j += 1;
            }
            j = ws(j);
            let name = if text[j..].starts_with('{') {
                let Some(e) = p.match_brace(j, text.len()) else { continue };
                let n = text[j + 1..e - 1].trim();
                j = e;
                n
            } else if text[j..].starts_with('\\') {
                let e = text[j + 1..].find(|c: char| !c.is_ascii_alphabetic()).map_or(text.len(), |x| j + 1 + x);
                let n = &text[j..e];
                j = e;
                n
            } else {
                continue;
            };
            if name.len() < 2 || !name.starts_with('\\') {
                continue;
            }
            j = ws(j);
            let (mut n, mut opt) = (0usize, None);
            if xparse {
                let Some(e) = p.match_brace(j, text.len()).filter(|_| text[j..].starts_with('{')) else { continue };
                let spec = &text[j + 1..e - 1];
                let Some((k, o)) = arg_spec(spec) else { continue };
                n = k;
                opt = o;
                j = ws(e);
            } else {
                if text[j..].starts_with('[') {
                    let Some(e) = text[j..].find(']') else { continue };
                    n = text[j + 1..j + e].trim().parse().unwrap_or(0);
                    j = ws(j + e + 1);
                }
                if text[j..].starts_with('[') {
                    let Some(e) = text[j..].find(']') else { continue };
                    opt = Some(text[j + 1..j + e].to_string());
                    j = ws(j + e + 1);
                }
            }
            if !text[j..].starts_with('{') {
                continue;
            }
            let Some(e) = p.match_brace(j, text.len()) else { continue };
            if e - j > 6000 || (cmd == "providecommand" && out.contains_key(name)) {
                continue;
            }
            // `##1`: defined inside another macro's body, only while that one
            // runs (\VFigurasNaColuna redefines \includegraphics in its columns)
            if text[j..e].contains("##") {
                continue;
            }
            out.insert(name.to_string(), json!({"n": n, "opt": opt, "body": &text[j + 1..e - 1]}));
        }
    }
    Value::Object(out)
}

/// xparse argument list: "m m", "O{x} m". Only an optional first argument is
/// supported; anything else (stars, tokens) returns None.
fn arg_spec(spec: &str) -> Option<(usize, Option<String>)> {
    let p = P::new(spec);
    let (mut n, mut opt, mut i) = (0, None, 0);
    while i < spec.len() {
        match spec.as_bytes()[i] {
            b' ' | b'+' | b'\n' => i += 1,
            b'm' => {
                n += 1;
                i += 1;
            }
            b'o' | b'O' if n == 0 => {
                n += 1;
                i += 1;
                opt = Some(String::new());
                if spec.as_bytes()[i - 1] == b'O' {
                    let e = p.match_brace(i, spec.len())?;
                    opt = Some(spec[i + 1..e - 1].to_string());
                    i = e;
                }
            }
            _ => return None,
        }
    }
    Some((n, opt))
}

/// xparse spec without its body argument (`O{} +b` -> "O{} ", true): the
/// body of the environment is then the last argument of its code.
fn spec_body(spec: &str) -> (String, bool) {
    let mut out = String::new();
    let mut d = 0;
    let mut body = false;
    for c in spec.chars() {
        match c {
            '{' => d += 1,
            '}' => d -= 1,
            'b' if d == 0 => {
                body = true;
                continue;
            }
            _ => {}
        }
        out.push(c);
    }
    (out, body)
}

/// `\newtcolorbox{x}[2][default]{...}` -> (2, Some("default"))
fn env_arity(args: &[(bool, &str)]) -> (usize, Option<String>) {
    let o: Vec<&str> = args.iter().skip(1).take_while(|a| a.0).map(|a| a.1).collect();
    (o.first().and_then(|x| x.trim().parse().ok()).unwrap_or(0), o.get(1).map(|x| x.to_string()))
}

/// Reads the options of a tcolorbox: colors, rules, paddings, title and fonts.
thread_local! {
    /// tcolorbox styles of the document (\tcbset{propainel/.style={...}}),
    /// set while `collect` reads it
    static TCB_STYLES: std::cell::RefCell<HashMap<String, String>> = std::cell::RefCell::new(HashMap::new());
}

/// \tcbset{name/.style={...}} and name/.append style={...}, in order.
fn tcb_styles(text: &str) -> HashMap<String, String> {
    let mut m: HashMap<String, String> = HashMap::new();
    for a in find_cmds(text, "tcbset") {
        let Some(o) = a.iter().find(|x| !x.0) else { continue };
        for kv in split_top(o.1) {
            let Some((k, v)) = kv.split_once('=') else { continue };
            let k = k.trim();
            let v = strip_braces(v.trim()).to_string();
            if let Some(n) = k.strip_suffix("/.style") {
                m.insert(n.trim().to_string(), v);
            } else if let Some(n) = k.strip_suffix("/.append style") {
                let e = m.entry(n.trim().to_string()).or_default();
                e.push(',');
                e.push_str(&v);
            }
        }
    }
    m
}

/// Options with the named styles they use written in place (propainel ->
/// enhanced jigsaw, frame hidden, arc=2.6mm, ...), a few levels deep.
fn expand_tcb(opts: &str, depth: usize) -> String {
    if depth > 4 {
        return opts.to_string();
    }
    TCB_STYLES.with(|t| {
        let t = t.borrow();
        split_top(opts)
            .into_iter()
            .map(|kv| {
                let k = kv.trim();
                if !k.contains('=') {
                    if let Some(v) = t.get(k) {
                        return expand_tcb(v, depth + 1);
                    }
                }
                kv
            })
            .collect::<Vec<_>>()
            .join(",")
    })
}

fn box_style(opts: &str, colors: &HashMap<String, (f64, f64, f64)>) -> Map<String, Value> {
    let opts = &expand_tcb(opts, 0);
    let mut st = Map::new();
    let mut boxrule_zero = false;
    let mut leftrule = false;
    for kv in split_top(opts) {
        let mut it = kv.splitn(2, '=');
        let k = it.next().unwrap_or("").trim();
        let v = it.next().unwrap_or("").trim();
        match k {
            "colback" | "colframe" | "coltitle" | "colbacktitle" => {
                if let Some(c) = eval(strip_braces(v), colors) {
                    st.insert(k.to_string(), json!(hex(c)));
                }
            }
            "title" => {
                let t = strip_braces(v);
                // \ifstrempty{#1}{}{ — #1} -> dropped along with the argument
                let t = match t.find("\\ifstrempty") {
                    Some(a) => &t[..a],
                    None => t,
                };
                st.insert("titletex".into(), json!(strip_braces(v)));
                let plain = flat_text(&parse_fragment(t)).replace("#1", "").trim().to_string();
                st.insert("title".into(), json!(plain));
            }
            "boxrule" => {
                let num: String = v.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
                boxrule_zero = num.parse::<f64>().map_or(false, |x| x == 0.0);
                if let Some(pt) = length_pt(v) {
                    st.insert("boxrule".into(), json!(pt));
                }
            }
            "leftrule" | "rightrule" | "toprule" | "bottomrule" | "arc" | "boxsep" | "left" | "right" | "top" | "bottom" | "toptitle" | "bottomtitle" | "before skip" | "after skip" => {
                if k == "leftrule" {
                    leftrule = true;
                }
                if let Some(pt) = length_pt(v) {
                    st.insert(k.replace(' ', "_"), json!(pt));
                }
            }
            // the title as a tab: boxed title style={colback=roxopas}
            "boxed title style" => {
                for kv2 in split_top(strip_braces(v)) {
                    let mut it2 = kv2.splitn(2, '=');
                    let k2 = it2.next().unwrap_or("").trim();
                    let v2 = it2.next().unwrap_or("").trim();
                    match k2 {
                        "colback" | "colframe" => {
                            if let Some(c) = eval(strip_braces(v2), colors) {
                                st.insert(if k2 == "colback" { "colbacktitle".into() } else { "colframetitle".into() }, json!(hex(c)));
                            }
                        }
                        "arc" | "left" | "right" | "top" | "bottom" => {
                            if let Some(pt) = length_pt(v2) {
                                st.insert(format!("title_{}", k2), json!(pt));
                            }
                        }
                        _ => {}
                    }
                }
            }
            k if k.starts_with("attach boxed title to") => {
                st.insert("boxedtitle".into(), json!(true));
                for (key, name) in [("xshift", "title_x"), ("yshift", "title_y")] {
                    if let Some(a) = v.find(key) {
                        let r = v[a + key.len()..].trim_start().trim_start_matches('=');
                        let val: String = r.trim().chars().take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-' || c.is_ascii_alphabetic()).collect();
                        if let Some(pt) = length_pt(&val) {
                            st.insert(name.into(), json!(pt));
                        }
                    }
                }
            }
            "frame hidden" | "frame empty" => {
                st.insert("frame_hidden".into(), json!(true));
            }
            "before upper" | "after upper" => {
                st.insert(k.replace(' ', "_"), json!(strip_braces(v)));
            }
            "fonttitle" => {
                st.insert("fonttitle".into(), json!(v));
                for z in ["Large", "large", "small", "footnotesize"] {
                    if v.contains(&format!("\\{}", z)) {
                        st.insert("titlesize".into(), json!(z));
                        break;
                    }
                }
            }
            "fontupper" => {
                st.insert("fontupper".into(), json!(v));
                if v.contains("\\itshape") {
                    st.insert("italic".into(), json!(true));
                }
                if v.contains("\\small") {
                    st.insert("small".into(), json!(true));
                }
            }
            _ => {}
        }
    }
    st.insert("tcb".into(), json!(true));
    if boxrule_zero && leftrule {
        st.insert("bar".into(), json!(true));
    }
    st
}

/// The opening code with the macros it calls that open a layout (columns,
/// a box, side margins) written in place, one level deep.
fn expand_layout_macros(code: &str, all: &Value) -> String {
    let p = P::new(code);
    let mut out = String::new();
    let mut i = 0;
    while let Some(k) = code[i..].find('\\') {
        let a = i + k;
        let name: String = code[a + 1..].chars().take_while(|c| c.is_ascii_alphabetic()).collect();
        out.push_str(&code[i..a]);
        i = a + 1 + name.len().max(1);
        let Some(d) = all.get(format!("\\{}", name)) else {
            out.push_str(&code[a..i.min(code.len())]);
            continue;
        };
        let body = d["body"].as_str().unwrap_or("");
        if !["\\begin{multicols}", "\\begin{tcolorbox}", "\\begin{adjustwidth}"].iter().any(|x| body.contains(x)) || body.contains("##") {
            out.push_str(&code[a..i]);
            continue;
        }
        // its arguments, {...} after the name
        let n = d["n"].as_u64().unwrap_or(0) as usize;
        let mut args = vec![];
        let mut j = i;
        for _ in 0..n {
            if !code[j..].starts_with('{') {
                break;
            }
            let Some(e) = p.match_brace(j, code.len()) else { break };
            args.push(code[j + 1..e - 1].to_string());
            j = e;
        }
        let mut b = body.to_string();
        for (k, v) in args.iter().enumerate() {
            b = b.replace(&format!("#{}", k + 1), v);
        }
        out.push_str(&b);
        i = j;
    }
    out.push_str(&code[i.min(code.len())..]);
    out
}

/// \ifstrequal{a}{b}{yes}{no}, \ifstrempty{a}{yes}{no} with literal text,
/// and \ifbool{name}{yes}{no} for the boolean given, settled in the text.
fn resolve_conds(code: &str, b: Option<(&str, bool)>) -> String {
    let mut s = code.to_string();
    for _ in 0..50 {
        let p = P::new(&s);
        let grp = |j: usize| -> Option<(String, usize)> {
            let t = s[j..].len() - s[j..].trim_start().len();
            let j = j + t;
            if !s[j..].starts_with('{') {
                return None;
            }
            let e = p.match_brace(j, s.len())?;
            Some((s[j + 1..e - 1].to_string(), e))
        };
        let mut changed = None;
        for (cmd, n) in [("\\ifstrequal", 4), ("\\ifstrempty", 3), ("\\ifbool", 3)] {
            let Some(a) = s.find(cmd) else { continue };
            let mut j = a + cmd.len();
            let mut g = vec![];
            for _ in 0..n {
                match grp(j) {
                    Some((x, e)) => {
                        g.push(x);
                        j = e;
                    }
                    None => break,
                }
            }
            if g.len() < n {
                continue;
            }
            let yes = match cmd {
                "\\ifstrequal" => {
                    if g[0].contains('#') || g[1].contains('#') {
                        continue;
                    }
                    g[0].trim() == g[1].trim()
                }
                "\\ifstrempty" => {
                    if g[0].contains('#') {
                        continue;
                    }
                    g[0].trim().is_empty()
                }
                _ => match b {
                    Some((name, v)) if name == g[0].trim() => v,
                    _ => continue,
                },
            };
            let pick = if yes { &g[n - 2] } else { &g[n - 1] };
            changed = Some(format!("{}{}{}", &s[..a], pick, &s[j..]));
            break;
        }
        match changed {
            Some(x) => s = x,
            None => break,
        }
    }
    s
}

/// What an opening code draws: a box (\begin{tcolorbox}[...] or a box of
/// the preamble), else columns and margins, plus the label it prints.
fn env_style(code: &str, boxes: &Map<String, Value>, lens: &HashMap<String, f64>, colors: &HashMap<String, (f64, f64, f64)>, common: &str) -> Map<String, Value> {
    if let Some(a) = code.find("\\begin{tcolorbox}") {
        let after = &code[a + "\\begin{tcolorbox}".len()..];
        let mut opts = bracket(after.trim_start()).unwrap_or("").to_string();
        // lengths of the preamble written by name: left=\PASExemplosPadding
        let mut names: Vec<(&String, &f64)> = lens.iter().collect();
        names.sort_by(|x, y| y.0.len().cmp(&x.0.len()));
        for (k, v) in names {
            opts = opts.replace(k.as_str(), &format!("{:.3}pt", v));
        }
        return box_style(&format!("{}{}", common, opts), colors);
    }
    if let Some(a) = code.find("\\begin{") {
        let inner = code[a + 7..].split('}').next().unwrap_or("");
        if let Some(Value::Object(b)) = boxes.get(inner) {
            return b.clone();
        }
    }
    let mut st = env_layout(code, lens).unwrap_or_default();
    st.insert("plain".into(), json!(true));
    if !code.contains("multicols") && code.len() < 600 {
        st.insert("opening".into(), json!(code));
    }
    st
}

/// Layout of an environment that isn't a box: columns (\begin{multicols}{2},
/// \columnsep), side margins (\begin{adjustwidth}{3mm}{3mm}) and the space
/// above and below the columns (\multicolsep).
fn env_layout(begin: &str, lens: &HashMap<String, f64>) -> Option<Map<String, Value>> {
    let len = |v: &str| -> Option<f64> {
        let v = strip_braces(v).trim();
        if let Some(x) = lens.get(v) {
            return Some(*x);
        }
        // \dimexpr\A+\B\relax
        if let Some(e) = v.strip_prefix("\\dimexpr") {
            let e = e.trim_end_matches("\\relax");
            return e.split('+').map(|t| lens.get(t.trim()).copied().or_else(|| length_pt(t.trim()))).sum();
        }
        length_pt(v)
    };
    let p = P::new(begin);
    let args_after = |cmd: &str| -> Vec<String> {
        let Some(a) = begin.find(cmd) else { return vec![] };
        let mut j = a + cmd.len();
        let mut out = vec![];
        while begin[j..].starts_with('{') {
            let Some(e) = p.match_brace(j, begin.len()) else { break };
            out.push(begin[j + 1..e - 1].to_string());
            j = e;
        }
        out
    };
    let mut m = Map::new();
    if let Some(n) = args_after("\\begin{multicols}").first().and_then(|x| x.trim().parse::<u32>().ok()) {
        m.insert("cols".into(), json!(n));
        if let Some(v) = args_after("\\setlength{\\columnsep}").first().and_then(|x| len(x)) {
            m.insert("colsep".into(), json!(v));
        }
        if let Some(v) = args_after("\\setlength{\\multicolsep}").first().and_then(|x| len(x)) {
            m.insert("colskip".into(), json!(v));
        }
    }
    let aw = args_after("\\begin{adjustwidth}");
    if aw.len() >= 2 {
        if let (Some(l), Some(r)) = (len(&aw[0]), len(&aw[1])) {
            m.insert("ml".into(), json!(l));
            m.insert("mr".into(), json!(r));
        }
    }
    (!m.is_empty()).then_some(m)
}

/// Colors, boxes, headings and macros defined in `text`, which must hold only
/// what the document really includes: a color redefined in an unused preamble
/// would be drawn wrong.
pub fn collect(text: &str) -> Value {
    TCB_STYLES.with(|t| *t.borrow_mut() = tcb_styles(text));
    let mut colors = base_colors();
    for args in find_cmds(text, "definecolor") {
        let br: Vec<&str> = args.iter().filter(|a| !a.0).map(|a| a.1).collect();
        if br.len() >= 3 {
            let v = br[2].trim();
            let c = match br[1].trim() {
                "HTML" => {
                    let h = u32::from_str_radix(v.trim_start_matches('#'), 16).ok();
                    h.map(|h| (((h >> 16) & 255) as f64 / 255.0, ((h >> 8) & 255) as f64 / 255.0, (h & 255) as f64 / 255.0))
                }
                "rgb" => {
                    let n: Vec<f64> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                    (n.len() == 3).then(|| (n[0], n[1], n[2]))
                }
                "RGB" => {
                    let n: Vec<f64> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                    (n.len() == 3).then(|| (n[0] / 255.0, n[1] / 255.0, n[2] / 255.0))
                }
                "gray" => v.parse().ok().map(|g: f64| (g, g, g)),
                _ => None,
            };
            if let Some(c) = c {
                colors.insert(br[0].trim().to_string(), c);
            }
        }
    }
    for args in find_cmds(text, "colorlet") {
        let br: Vec<&str> = args.iter().filter(|a| !a.0).map(|a| a.1).collect();
        if br.len() >= 2 {
            if let Some(c) = eval(br[1], &colors) {
                colors.insert(br[0].trim().to_string(), c);
            }
        }
    }

    // \tcbset{...} applies to every box
    let common: String = find_cmds(text, "tcbset").iter().filter_map(|a| a.first()).map(|a| format!("{},", a.1)).collect();
    let mut out = Map::new();
    for args in find_cmds(text, "newtcolorbox") {
        let br: Vec<&str> = args.iter().filter(|a| !a.0).map(|a| a.1).collect();
        if br.len() < 2 {
            continue;
        }
        let name = br[0].trim().to_string();
        let mut st = box_style(&format!("{}{}", common, br[1]), &colors);
        let (n, opt) = env_arity(&args);
        st.insert("nargs".into(), json!(n));
        st.insert("optarg".into(), json!(opt));
        out.insert(name, Value::Object(st));
    }
    // \renewtcolorbox: the later definition replaces the box
    for args in find_cmds(text, "renewtcolorbox") {
        let br: Vec<&str> = args.iter().filter(|a| !a.0).map(|a| a.1).collect();
        if br.len() < 2 {
            continue;
        }
        let mut st = box_style(&format!("{}{}", common, br[1]), &colors);
        let (n, opt) = env_arity(&args);
        st.insert("nargs".into(), json!(n));
        st.insert("optarg".into(), json!(opt));
        out.insert(br[0].trim().to_string(), Value::Object(st));
    }
    // lengths set in the preamble (\setlength{\PASExemplosPadding}{3mm}), for layouts
    let mut lens: HashMap<String, f64> = HashMap::new();
    for args in find_cmds(text, "setlength") {
        let br: Vec<&str> = args.iter().filter(|a| !a.0).map(|a| a.1).collect();
        if br.len() >= 2 && !br[1].contains('#') {
            if let Some(v) = length_pt(br[1]) {
                lens.insert(br[0].trim().to_string(), v);
            }
        }
    }
    // \newenvironment{resolvido}[1][]{...\begin{resolvidobox}...}{...}
    let mut envs: Vec<(bool, Vec<(bool, &str)>)> = find_cmds(text, "newenvironment").into_iter().map(|a| (false, a)).collect();
    envs.extend(find_cmds(text, "NewDocumentEnvironment").into_iter().map(|a| (true, a)));
    // opening code of each environment that prints its arguments: "#envs"
    let mut opening = Map::new();
    for (xparse, args) in envs {
        let br: Vec<&str> = args.iter().filter(|a| !a.0).map(|a| a.1).collect();
        if br.len() >= if xparse { 3 } else { 2 } {
            let name = br[0].trim();
            let br_spec = if xparse { br[1] } else { "" };
            let br_begin = br[if xparse { 2 } else { 1 }];
            // (+b: the body is an argument, the code is the whole environment, not a title)
            if br_begin.contains('#') && !(xparse && br_spec.contains('b')) {
                let (n, opt) = if xparse { arg_spec(br_spec).unwrap_or((0, None)) } else { env_arity(&args) };
                opening.insert(name.into(), json!({"nargs": n, "optarg": opt, "body": br_begin}));
            }
            if let Some(a) = br_begin.find("\\begin{") {
                let r = &br_begin[a + 7..];
                if let Some(e) = r.find('}') {
                    let inner = &r[..e];
                    let st = if inner == "tcolorbox" {
                        // the options are written right there: \begin{tcolorbox}[...]
                        let after = &r[e + 1..];
                        let opts = bracket(after).unwrap_or("");
                        Some(Value::Object(box_style(&format!("{}{}", common, opts), &colors)))
                    } else {
                        out.get(inner).cloned()
                    };
                    if let Some(mut st) = st {
                        let (n, opt) = if xparse { arg_spec(br_spec).unwrap_or((0, None)) } else { env_arity(&args) };
                        if let Some(o) = st.as_object_mut() {
                            o.insert("nargs".into(), json!(n));
                            o.insert("optarg".into(), json!(opt));
                            if let Some(k) = ["itemize", "enumerate"].iter().find(|l| br_begin.contains(&format!("\\begin{{{}}}", l))) {
                                o.insert("list".into(), json!(k));
                            }
                        }
                        out.entry(name.to_string()).or_insert(st);
                    }
                }
            }
            if !out.contains_key(name) {
                if let Some(mut l) = env_layout(br_begin, &lens) {
                    l.insert("plain".into(), json!(true));
                    out.insert(name.to_string(), Value::Object(l));
                }
            }
        }
    }
    // \renewenvironment / \RenewDocumentEnvironment: the last word. A box
    // redefined as a plain environment (a colored label, two columns) is no
    // longer drawn as a box.
    let mut renvs: Vec<(bool, Vec<(bool, &str)>)> = find_cmds(text, "renewenvironment").into_iter().map(|a| (false, a)).collect();
    renvs.extend(find_cmds(text, "RenewDocumentEnvironment").into_iter().map(|a| (true, a)));
    for (xparse, args) in renvs {
        let br: Vec<&str> = args.iter().filter(|a| !a.0).map(|a| a.1).collect();
        if br.len() < if xparse { 3 } else { 2 } {
            continue;
        }
        let name = br[0].trim();
        // \RenewDocumentEnvironment inside another definition (##1) is local to it
        let br_begin = br[if xparse { 2 } else { 1 }];
        if br_begin.contains("##") {
            continue;
        }
        let (n, opt) = if xparse { arg_spec(br[1]).unwrap_or((0, None)) } else { env_arity(&args) };
        let inner = br_begin.find("\\begin{").and_then(|a| br_begin[a + 7..].split('}').next());
        let boxed = inner.and_then(|i| if i == "tcolorbox" { None } else { out.get(i).cloned() });
        let st = match boxed {
            Some(mut v) => {
                if let Some(o) = v.as_object_mut() {
                    o.insert("nargs".into(), json!(n));
                    o.insert("optarg".into(), json!(opt));
                }
                v
            }
            None => {
                let mut l = env_layout(br_begin, &lens).unwrap_or_default();
                l.insert("plain".into(), json!(true));
                l.insert("nargs".into(), json!(n));
                l.insert("optarg".into(), json!(opt));
                // what it prints when it opens: \PASRotuloExemplo{ambarpas}{COMO A BANCA COBRA PAS}
                if !br_begin.contains("multicols") && br_begin.len() < 600 && !(xparse && br[1].contains('b')) {
                    opening.insert(name.into(), json!({"nargs": n, "optarg": opt, "body": br_begin}));
                } else {
                    opening.remove(name);
                }
                Value::Object(l)
            }
        };
        out.insert(name.to_string(), st);
    }
    // \titleformat{\section}{\normalfont\Large\bfseries\color{verdebio}}... -> "#section"
    let tp = P::new(text);
    let mut from = 0;
    while let Some(k) = text[from..].find("\\titleformat{") {
        let a = from + k + "\\titleformat".len();
        from = a;
        // arguments {name}[shape]{format}, possibly with line breaks between them
        let mut br: Vec<&str> = vec![];
        let mut j = a;
        let mut shape = "hang";
        let mut after_code = "";
        while br.len() < 5 && j < text.len() {
            let rest = &text[j..];
            let t = rest.len() - rest.trim_start().len();
            // a blank line ends the command
            if rest[..t].matches('\n').count() > 1 {
                break;
            }
            j += t;
            if text[j..].starts_with('[') {
                if br.len() == 1 {
                    match text[j..].find(']') {
                        Some(e) => { shape = &text[j + 1..j + e]; j += e + 1; continue; }
                        None => break,
                    }
                }
                break;
            }
            if !text[j..].starts_with('{') {
                break;
            }
            let Some(e) = tp.match_brace(j, text.len()) else { break };
            br.push(&text[j + 1..e - 1]);
            j = e;
        }
        if br.len() < 2 {
            continue;
        }
        // [after code] following the 5th argument: \titlerule under the title
        if br.len() == 5 {
            let rest = &text[j..];
            let t = rest.len() - rest.trim_start().len();
            if rest[t..].starts_with('[') {
                let mut d = 0;
                for (i, c) in rest[t..].char_indices() {
                    match c {
                        '[' | '{' => d += 1,
                        ']' | '}' => {
                            d -= 1;
                            if d == 0 {
                                after_code = &rest[t + 1..t + i];
                                break;
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        // {\section}, {name=\section} or {name=\section, numberless} ("#section*")
        let raw = br[0].trim().trim_start_matches("name=");
        let (base, numberless) = match raw.split_once(',') {
            Some((b, rest)) => (b.trim(), rest.contains("numberless")),
            None => (raw, false),
        };
        let name_s = format!("{}{}", base.trim_start_matches('\\'), if numberless { "*" } else { "" });
        let name = name_s.as_str();
        let f = br[1];
        let mut st = serde_json::Map::new();
        for z in ["Huge", "huge", "LARGE", "Large", "large", "normalsize", "small"] {
            if f.contains(&format!("\\{}", z)) {
                st.insert("size".into(), json!(z));
                break;
            }
        }
        // \fontsize{14}{17}: size in pt
        if let Some(k) = f.find("\\fontsize{") {
            if let Some(pt) = f[k + 10..].split('}').next().and_then(|x| x.trim().parse::<f64>().ok()) {
                st.insert("pt".into(), json!(pt));
            }
        }
        if f.contains("\\sffamily") {
            st.insert("sf".into(), json!(true));
        }
        if let Some(k) = after_code.find("\\titlerule") {
            let th = after_code[k..].strip_prefix("\\titlerule[").and_then(|r| r.split(']').next()).and_then(length_pt).unwrap_or(0.4);
            st.insert("rule".into(), json!(th));
        }
        // the title is drawn by a macro of the document (a panel, a box):
        // \titleformat{\chapter}...{\prochapterpanel{\thechapter}{#1}}
        let code = format!("{}{}", f, br.get(4).copied().unwrap_or(""));
        const PLAIN: &[&str] = &["MakeUppercase", "uppercase", "textbf", "textit", "textsf", "textsc", "emph", "color", "textcolor", "hspace", "quad", "thechapter", "thesection", "thesubsection", "selectfont", "fontsize", "raggedright", "centering", "filcenter", "filright", "normalfont", "bfseries", "sffamily", "itshape", "Huge", "huge", "LARGE", "Large", "large", "normalsize", "small", "makebox", "space", "chaptertitlename", "probadge"];
        let drawn = ["tcolorbox", "tikz", "colorbox", "\\rule", "\\hrule"].iter().any(|k| code.contains(k)) || {
            let b4 = br.get(4).copied().unwrap_or("");
            let mut user = false;
            let mut i = 0;
            while let Some(k) = b4[i..].find('\\') {
                let a = i + k + 1;
                let n: String = b4[a..].chars().take_while(|c| c.is_ascii_alphabetic()).collect();
                i = a + n.len().max(1);
                if !n.is_empty() && !PLAIN.contains(&n.as_str()) && b4[i..].trim_start().starts_with('{') {
                    user = true;
                }
            }
            user && b4.contains("#1")
        };
        if drawn {
            st.insert("drawn".into(), json!(true));
        }
        st.insert("bold".into(), json!(f.contains("\\bfseries")));
        st.insert("shape".into(), json!(shape));
        if let Some(l) = br.get(2) {
            st.insert("label".into(), json!(l));
        }
        if let Some(pt) = br.get(3).and_then(|x| length_pt(x)) {
            st.insert("sep".into(), json!(pt));
        }
        if let Some(k) = f.find("\\color{") {
            if let Some(e) = f[k + 7..].find('}') {
                if let Some(c) = eval(&f[k + 7..k + 7 + e], &colors) {
                    st.insert("color".into(), json!(hex(c)));
                }
            }
        }
        out.insert(format!("#{}", name), Value::Object(st));
    }
    // \titlespacing*{\section}{left}{before}{after}
    for args in find_cmds(&text.replace("\\titlespacing*", "\\titlespacing"), "titlespacing") {
        let br: Vec<&str> = args.iter().filter(|a| !a.0).map(|a| a.1).collect();
        if br.len() < 4 {
            continue;
        }
        let first = |x: &str| length_pt(x.split_whitespace().next().unwrap_or(""));
        if let Some(st) = out.entry(format!("#{}", br[0].trim().trim_start_matches('\\'))).or_insert(json!({})).as_object_mut() {
            if let (Some(b), Some(a)) = (first(br[2]), first(br[3])) {
                st.insert("before".into(), json!(b));
                st.insert("after".into(), json!(a));
            }
        }
    }
    // enumitem: \setlist{...} for every list, \setlist[name]{...} for one
    for args in find_cmds(text, "setlist") {
        let which = args.iter().find(|a| a.0).map_or("*", |a| a.1.trim());
        if let Some(o) = args.iter().find(|a| !a.0) {
            out.insert(format!("#list:{}", which), json!(o.1));
        }
    }
    for args in find_cmds(text, "newlist") {
        let br: Vec<&str> = args.iter().filter(|a| !a.0).map(|a| a.1.trim()).collect();
        if br.len() >= 2 {
            out.insert(format!("#newlist:{}", br[0]), json!(br[1]));
        }
    }
    for args in find_cmds(text, "newtheorem") {
        let br: Vec<&str> = args.iter().filter(|a| !a.0).map(|a| a.1.trim()).collect();
        if br.len() >= 2 {
            out.insert(br[0].to_string(), json!({"theorem": br[1]}));
        }
    }
    let options = |cmd: &str| find_cmds(text, cmd).iter().filter(|a| a.first().map_or(false, |x| !x.0)).map(|a| a[0].1).collect::<Vec<_>>().join(",");
    out.insert("#caption".into(), json!(options("captionsetup")));
    let hy = options("hypersetup");
    if hy.contains("colorlinks") && !hy.contains("colorlinks=false") {
        let c = split_top(&hy).iter().rev().find_map(|kv| kv.trim().strip_prefix("linkcolor=").map(|v| strip_braces(v).trim().to_string()));
        if let Some(c) = eval(c.as_deref().unwrap_or("red"), &colors) {
            out.insert("#link".into(), json!(hex(c)));
        }
    }
    out.insert("#colors".into(), json!(colors.iter().map(|(k, c)| (k.clone(), hex(*c))).collect::<HashMap<_, _>>()));
    // boxes with their options written in the text: \begin{tcolorbox}[...]
    let mut inline = Map::new();
    let mut from = 0;
    while let Some(k) = text[from..].find("\\begin{tcolorbox}[") {
        from += k + "\\begin{tcolorbox}".len();
        if let Some(o) = bracket(&text[from..]) {
            inline.entry(o.to_string()).or_insert_with(|| Value::Object(box_style(&format!("{}{}", common, o), &colors)));
        }
    }
    out.insert("#inline".into(), Value::Object(inline));
    out.insert("#envs".into(), Value::Object(opening));
    // opening and closing code of every environment (the last definition), and
    // \AtBeginEnvironment hooks: what the page draws for an environment used
    // inside a macro, and which booleans (\booltrue{vcontexto}) it turns on
    let mut found: Vec<(String, usize, Option<String>, String, String, bool, bool)> = vec![];
    let mut bodyargs: Vec<String> = vec![];
    for (cmd, xparse) in [("newenvironment", false), ("NewDocumentEnvironment", true), ("renewenvironment", false), ("RenewDocumentEnvironment", true)] {
        for args in find_cmds(text, cmd) {
            let br: Vec<&str> = args.iter().filter(|a| !a.0).map(|a| a.1).collect();
            let need = if xparse { 4 } else { 3 };
            if br.len() < need {
                continue;
            }
            let (spec, bodyarg) = if xparse { spec_body(br[1]) } else { (String::new(), false) };
            let (n, opt) = if xparse { arg_spec(&spec).unwrap_or((0, None)) } else { env_arity(&args) };
            let k = if xparse { 2 } else { 1 };
            found.push((br[0].trim().to_string(), n, opt, br[k].to_string(), br[k + 1].to_string(), cmd.starts_with("renew") || cmd.starts_with("Renew"), bodyarg));
        }
    }
    // a definition written inside another one's code (with ##1) holds only
    // there: it goes to "#scoped", not here
    let mut code = Map::new();
    let mut renewed: Vec<String> = vec![];
    for (i, (name, n, opt, begin, end, renew, bodyarg)) in found.iter().enumerate() {
        // inside another environment's code, or written with ##1 only (its
        // parameters doubled: it is defined inside a macro's body)
        let all_doubled = |t: &str| {
            let b = t.as_bytes();
            let mut k = 0;
            let mut any = false;
            while k < b.len() {
                if b[k] == b'#' {
                    if k + 1 < b.len() && b[k + 1] == b'#' {
                        any = true;
                        k += 2;
                        continue;
                    }
                    return false;
                }
                k += 1;
            }
            any
        };
        let nested = (*n > 0 && all_doubled(&format!("{}{}", begin, end)))
            || found.iter().enumerate().any(|(j, o)| j != i && o.3.len() > begin.len() && o.3.contains(begin.as_str()) && o.3.contains(&format!("{{{}}}", name)));
        if !nested {
            code.insert(name.clone(), json!({"nargs": n, "optarg": opt, "begin": begin, "end": end, "bodyarg": bodyarg}));
            if *bodyarg {
                bodyargs.push(name.clone());
            } else {
                bodyargs.retain(|x| x != name);
            }
            if *renew {
                renewed.push(name.clone());
            }
        }
    }
    // How each environment is drawn, from its last definition, with the
    // layout macros it calls expanded: a box, columns, or a plain label. It
    // can depend on how it is used: \ifstrequal{#1}{uma} (a variant per
    // argument, "byarg") and \ifbool{vcontexto} (a variant per boolean, "bybool").
    {
        let all = defs(text);
        let boxes: Map<String, Value> = out.iter().filter(|(_, v)| v.get("tcb").is_some()).map(|(k, v)| (k.clone(), v.clone())).collect();
        for (name, v) in &code {
            let _ = &renewed;
            let begin = v["begin"].as_str().unwrap_or("");
            if begin.contains("##") && !begin.contains("multicols") && !begin.contains("tcolorbox") && !begin.contains("\\begin{") {
                continue;
            }
            let n = v["nargs"].as_u64().unwrap_or(0) as usize;
            let opt = v["optarg"].as_str().map(String::from);
            let expanded = expand_layout_macros(begin, &all);
            let variant = |arg1: Option<&str>, b: Option<(&str, bool)>| -> Map<String, Value> {
                let mut c = expanded.clone();
                if let Some(a) = arg1.or(opt.as_deref()) {
                    c = c.replace("#1", a);
                }
                let c = resolve_conds(&c, b);
                let mut st = env_style(&c, &boxes, &lens, &colors, &common);
                if bodyargs.contains(name) {
                    st.remove("opening");
                }
                // the label keeps #1: each use fills it with its own argument
                if st.contains_key("opening") {
                    let keep = resolve_conds(&expanded, b);
                    let keep = match arg1 {
                        Some(a) => resolve_conds(&keep.replace("{#1}", &format!("{{{}}}", a)), b),
                        None => keep,
                    };
                    st.insert("opening".into(), json!(keep));
                }
                st.insert("nargs".into(), json!(n));
                st.insert("optarg".into(), json!(opt));
                st
            };
            let mut st = variant(None, None);
            // a boolean that changes the layout: one of its branches opens an environment
            let mut from = 0;
            while let Some(k) = expanded[from..].find("\\ifbool{") {
                let a = from + k + 8;
                from = a;
                let Some(e) = expanded[a..].find('}') else { break };
                let b = expanded[a..a + e].trim().to_string();
                let rest = &expanded[a + e + 1..];
                let branches = &rest[..rest.len().min(400)];
                if !branches.trim_start().starts_with('{') || !branches.contains("\\begin{") || branches.contains("##") {
                    continue;
                }
                let on = variant(None, Some((&b, true)));
                let off = variant(None, Some((&b, false)));
                st = off.clone();
                st.insert("bybool".into(), json!({"name": b, "on": on, "off": off}));
                break;
            }
            // literals compared with the first argument
            let mut byarg = Map::new();
            let mut from = 0;
            while let Some(k) = expanded[from..].find("\\ifstrequal{#1}{") {
                let a = from + k + "\\ifstrequal{#1}{".len();
                from = a;
                if let Some(e) = expanded[a..].find('}') {
                    let lit = expanded[a..a + e].trim().to_string();
                    byarg.insert(lit.clone(), Value::Object(variant(Some(&lit), None)));
                }
            }
            if !byarg.is_empty() {
                st.insert("byarg".into(), Value::Object(byarg));
            }
            out.insert(name.clone(), Value::Object(st));
        }
    }
    // definitions made inside an environment's opening code (`##1`): they hold
    // only within it. pasexemplos redefines \itemreal, vgrupo, vcomentario...
    let mut scoped = Map::new();
    for (name, v) in &code {
        let begin = v["begin"].as_str().unwrap_or("");
        if !begin.contains("##") {
            continue;
        }
        let inner = begin.replace("##", "#");
        let d = defs(&inner);
        let mut ec = Map::new();
        for (cmd, xparse) in [("renewenvironment", false), ("RenewDocumentEnvironment", true), ("newenvironment", false), ("NewDocumentEnvironment", true)] {
            for args in find_cmds(&inner, cmd) {
                let br: Vec<&str> = args.iter().filter(|a| !a.0).map(|a| a.1).collect();
                let need = if xparse { 4 } else { 3 };
                if br.len() < need || br.iter().any(|x| x.contains("##")) {
                    continue;
                }
                let (spec, bodyarg) = if xparse { spec_body(br[1]) } else { (String::new(), false) };
                let (n, opt) = if xparse { arg_spec(&spec).unwrap_or((0, None)) } else { env_arity(&args) };
                let k = if xparse { 2 } else { 1 };
                ec.insert(br[0].trim().to_string(), json!({"nargs": n, "optarg": opt, "begin": br[k], "end": br[k + 1], "bodyarg": bodyarg}));
            }
        }
        if d.as_object().map_or(false, |o| !o.is_empty()) || !ec.is_empty() {
            scoped.insert(name.clone(), json!({"defs": d, "envcode": ec}));
        }
    }
    out.insert("#scoped".into(), Value::Object(scoped));
    // macros that, when called in the text, redefine others from there on
    // (\PASPrepararExemplos renews \matcomentario): "#macroscoped"
    let mut mscoped = Map::new();
    for cmd in ["newcommand", "renewcommand", "providecommand", "DeclareRobustCommand"] {
        for args in find_cmds(text, cmd) {
            let br: Vec<&str> = args.iter().filter(|a| !a.0).map(|a| a.1).collect();
            if br.len() < 2 || !br[br.len() - 1].contains("##") {
                continue;
            }
            let name = br[0].trim();
            let body = br[br.len() - 1];
            let d = defs(&body.replace("##", "#"));
            if d.as_object().map_or(false, |o| !o.is_empty()) {
                mscoped.insert(name.to_string(), d);
            }
        }
    }
    out.insert("#macroscoped".into(), Value::Object(mscoped));
    // a frame drawn around columns by a macro the opening code calls
    // (\PASAtivarBordaExemplos: tikz, draw=cinzapas!45, line width=.4pt)
    let all_defs = defs(text);
    for (name, v) in &code {
        let begin = expand_layout_macros(v["begin"].as_str().unwrap_or(""), &all_defs);
        let Some(st) = out.get_mut(name).and_then(|x| x.as_object_mut()) else { continue };
        if !st.contains_key("cols") {
            continue;
        }
        for m in begin.split('\\').skip(1) {
            let cmd: String = m.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
            let Some(body) = all_defs.get(format!("\\{}", cmd)).and_then(|d| d["body"].as_str()) else { continue };
            if !body.contains("tikzpicture") || !body.contains("\\draw") {
                continue;
            }
            let opt = |k: &str| body.find(&format!("{}=", k)).map(|a| body[a + k.len() + 1..].split([',', ']']).next().unwrap_or("").trim().to_string());
            if let Some(c) = opt("draw").and_then(|c| eval(&c, &colors)) {
                st.insert("border".into(), json!(hex(c)));
                st.insert("borderw".into(), json!(opt("line width").and_then(|w| length_pt(&w)).unwrap_or(0.4)));
                st.insert("borderarc".into(), json!(opt("rounded corners").and_then(|w| length_pt(&w)).unwrap_or(0.0)));
                break;
            }
        }
    }
    out.insert("#envcode".into(), Value::Object(code));
    let mut hooks = Map::new();
    for args in find_cmds(text, "AtBeginEnvironment") {
        let br: Vec<&str> = args.iter().filter(|a| !a.0).map(|a| a.1).collect();
        if br.len() >= 2 {
            let prev = hooks.get(br[0].trim()).and_then(|v| v.as_str()).unwrap_or("").to_string();
            hooks.insert(br[0].trim().to_string(), json!(format!("{}{}", prev, br[1])));
        }
    }
    out.insert("#atbegin".into(), Value::Object(hooks));
    out.insert("#defs".into(), defs(text));
    Value::Object(out)
}
