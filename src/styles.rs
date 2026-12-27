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

/// `\newtcolorbox{x}[2][default]{...}` -> (2, Some("default"))
fn env_arity(args: &[(bool, &str)]) -> (usize, Option<String>) {
    let o: Vec<&str> = args.iter().skip(1).take_while(|a| a.0).map(|a| a.1).collect();
    (o.first().and_then(|x| x.trim().parse().ok()).unwrap_or(0), o.get(1).map(|x| x.to_string()))
}

/// Reads the options of a tcolorbox: colors, rules, paddings, title and fonts.
fn box_style(opts: &str, colors: &HashMap<String, (f64, f64, f64)>) -> Map<String, Value> {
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

/// Colors, boxes, headings and macros defined in `text`, which must hold only
/// what the document really includes: a color redefined in an unused preamble
/// would be drawn wrong.
pub fn collect(text: &str) -> Value {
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
            if br_begin.contains('#') {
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
        }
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
        while br.len() < 4 && j < text.len() {
            let rest = &text[j..];
            let t = rest.len() - rest.trim_start().len();
            j += t;
            if text[j..].starts_with('[') {
                match text[j..].find(']') {
                    Some(e) => { shape = &text[j + 1..j + e]; j += e + 1; continue; }
                    None => break,
                }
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
        let name = br[0].trim().trim_start_matches('\\');
        let f = br[1];
        let mut st = serde_json::Map::new();
        for z in ["Huge", "huge", "LARGE", "Large", "large", "normalsize", "small"] {
            if f.contains(&format!("\\{}", z)) {
                st.insert("size".into(), json!(z));
                break;
            }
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
    out.insert("#defs".into(), defs(text));
    Value::Object(out)
}
