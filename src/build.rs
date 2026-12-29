//! Compilação em segundo plano (tectonic + SyncTeX) e mapa
//! linha do fonte -> retângulos nas páginas do PDF.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Origem de cada linha do arquivo achatado: (índice do arquivo, linha 1-based).
#[derive(Default, Clone)]
pub struct LineMap {
    pub files: Vec<String>,
    pub lines: Vec<(u16, u32)>,
}

pub const NO_FILE: u16 = u16::MAX;

/// Nome do arquivo compilado na pasta temporária (o \jobname). Não pode ser
/// "main": a pasta do projeto entra no caminho de busca, e o TeX, não achando
/// `main.aux`/`main.out`/`main.toc` na pasta temporária, lia os do projeto,
/// que são de outro documento (e às vezes de uma compilação interrompida).
const JOB: &str = "texeditorbuild";

fn job_file(dir: &Path, ext: &str) -> PathBuf {
    dir.join(format!("{}.{}", JOB, ext))
}

/// Primeira linha do arquivo compilado: escreve no .log as medidas da página
/// (em pt), já com o geometry aplicado.
pub const GEOM_PROBE: &str = "\\makeatletter\\ifdefined\\AddToHook\\AddToHook{begindocument/end}{\\typeout{TEXEDG \\strip@pt\\textwidth\\space\\strip@pt\\textheight\\space\\f@size\\space\\strip@pt\\dimexpr\\baselineskip\\relax\\space\\strip@pt\\parindent\\space\\strip@pt\\dimexpr\\parskip\\relax}\\typeout{TEXEDM \\strip@pt\\dimexpr1in+\\voffset+\\topmargin+\\headheight+\\headsep\\relax\\space\\strip@pt\\dimexpr1in+\\hoffset+\\oddsidemargin\\relax\\space\\strip@pt\\dimexpr1in+\\hoffset+\\evensidemargin\\relax\\space\\strip@pt\\paperwidth\\space\\strip@pt\\paperheight}\\typeout{TEXEDF \\fontname\\font}{\\bfseries\\typeout{TEXEDB \\fontname\\font}}{\\itshape\\typeout{TEXEDI \\fontname\\font}}{\\bfseries\\itshape\\typeout{TEXEDZ \\fontname\\font}}{\\sffamily\\typeout{TEXEDS \\fontname\\font}}}\\fi\\makeatother\n";

/// Vai na mesma linha do GEOM_PROBE: põe as imagens em modo draft (caixa do
/// mesmo tamanho, sem embutir o arquivo). O editor desenha as imagens a partir
/// do disco, e o PDF só serve para medir as páginas; embutir centenas de MB de
/// PNG deixa a compilação lenta e o PDF pesado demais para o pdf.js.
/// Only with `TEX_EDITOR_DRAFT_IMAGES=1` (see draft_mode).
pub fn draft_images() -> &'static str {
    if !draft_mode() {
        ""
    } else {
        "\\AtBeginDocument{\\expandafter\\ifx\\csname KV@Gin@draft\\endcsname\\relax\\else\\setkeys{Gin}{draft}\\fi}"
    }
}

/// Vai na mesma linha do GEOM_PROBE: cada \\includegraphics escreve em
/// `<job>.img` onde caiu na página (\\pdfsavepos, resolvido ao enviar a
/// página), seu tamanho, a largura da linha ali e o arquivo. A página do
/// editor é o PDF; com isso ela põe as imagens (o PDF as tem como molduras
/// vazias, ver draft_images) e as alças para mudar a largura.
pub const IMG_PROBE: &str = "\\makeatletter\\ifdefined\\pdfsavepos\\AtBeginDocument{\\newwrite\\texed@img\\immediate\\openout\\texed@img=\\jobname.img\\relax\\ifcsname includegraphics\\space\\endcsname\\expandafter\\let\\expandafter\\texed@IG\\csname includegraphics\\space\\endcsname\\else\\let\\texed@IG\\includegraphics\\fi\\def\\texed@pg{\\ifdefined\\ReadonlyShipoutCounter\\ReadonlyShipoutCounter\\else\\c@page\\fi}\\def\\texed@a#1{\\@ifnextchar[{\\texed@b{#1}}{\\texed@b{#1}[]}}\\def\\texed@b#1[#2]#3{\\setbox\\z@\\hbox{\\ifx\\relax#2\\relax\\texed@IG#1{#3}\\else\\texed@IG#1[#2]{#3}\\fi}\\edef\\texed@w{\\noexpand\\write\\texed@img{\\the\\wd\\z@\\space\\the\\ht\\z@\\space\\the\\dp\\z@\\space\\the\\linewidth\\space\\noexpand\\the\\noexpand\\pdflastxpos\\space\\noexpand\\the\\noexpand\\pdflastypos\\space\\noexpand\\the\\texed@pg\\space\\detokenize{#3}}}\\pdfsavepos\\texed@w\\box\\z@}\\DeclareRobustCommand\\includegraphics{\\leavevmode\\@ifstar{\\texed@a*}{\\texed@a{}}}}\\fi\\makeatother";

/// An image as it came out in the PDF (bp, from the top left of the page).
#[derive(Clone, serde::Serialize)]
pub struct Img {
    pub p: u32,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    /// \\linewidth where it is, in bp
    pub lw: f32,
    pub file: String,
}

/// Lines of `<job>.img`: "W H D LW X Y SHIPPED file" (pt, pt, pt, pt, sp, sp).
fn images_of(txt: &str, page_h: f32, page_base: i64) -> Vec<Img> {
    let bp = |pt: f32| pt * 72.0 / 72.27;
    let pt = |s: &str| s.trim_end_matches("pt").parse::<f32>().ok();
    txt.lines()
        .filter_map(|l| {
            let mut it = l.splitn(8, ' ');
            let (w, h, d, lw) = (pt(it.next()?)?, pt(it.next()?)?, pt(it.next()?)?, pt(it.next()?)?);
            let x: f32 = it.next()?.parse().ok()?;
            let y: f32 = it.next()?.parse().ok()?;
            let shipped: i64 = it.next()?.parse().ok()?;
            let file = it.next()?.trim().to_string();
            let (x, base) = (bp(x / 65536.0), page_h - bp(y / 65536.0));
            Some(Img { p: (shipped + page_base).max(1) as u32, x0: x, y0: base - bp(h), x1: x + bp(w), y1: base + bp(d), lw: bp(lw), file })
        })
        .collect()
}

/// Images go into the PDF (the default). `TEX_EDITOR_DRAFT_IMAGES=1` builds
/// with empty frames instead (faster, a light PDF); the page then lays the
/// pictures over them from their files.
pub fn draft_mode() -> bool {
    std::env::var("TEX_EDITOR_DRAFT_IMAGES").map_or(false, |v| v == "1")
}

/// Medidas da página, em pt.
#[derive(Clone, Copy, Default, serde::Serialize)]
pub struct Geom {
    pub tw: f32,
    pub th: f32,
    pub fs: f32,
    pub bs: f32,
    pub pi: f32,
    pub ps: f32,
    pub top: f32,
    pub odd: f32,
    pub even: f32,
    pub pw: f32,
    pub ph: f32,
}

fn geom_of(log: &str) -> Option<Geom> {
    let nums = |tag: &str| -> Vec<f32> {
        log.lines().find_map(|l| l.strip_prefix(tag)).map(|r| r.split_whitespace().filter_map(|x| x.parse().ok()).collect()).unwrap_or_default()
    };
    let a = nums("TEXEDG ");
    let b = nums("TEXEDM ");
    (a.len() == 6 && b.len() == 5).then(|| Geom { tw: a[0], th: a[1], fs: a[2], bs: a[3], pi: a[4], ps: a[5], top: b[0], odd: b[1], even: b[2], pw: b[3], ph: b[4] })
}

/// Fonts of the body text (regular, bold, italic, bold italic) as TeX names
/// them: a file ("lmsans10-regular") or an installed family ("Inter").
/// Font files the document loads from its own folders (fontspec `Path=`),
/// by name without extension: served to the page under /font/.
pub static PROJECT_FONTS: std::sync::LazyLock<Mutex<HashMap<String, PathBuf>>> = std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));

/// Names for the page: a file of the project ("../fontes/x-regular.otf",
/// relative to the main's folder) is registered and goes by "x-regular";
/// a name of tectonic's cache or of the system goes as it is.
fn page_fonts(raw: Vec<String>, main_dir: &Path) -> Vec<String> {
    raw.into_iter()
        .map(|f| {
            let p = Path::new(&f);
            let is_file = f.contains('/') || f.ends_with(".otf") || f.ends_with(".ttf");
            if !is_file {
                return f;
            }
            let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            let abs = main_dir.join(p);
            if abs.is_file() {
                PROJECT_FONTS.lock().unwrap().insert(stem.clone(), abs);
            }
            stem
        })
        .collect()
}

fn fonts_of(log: &str) -> Vec<String> {
    let one = |tag: &str| {
        let l = log.lines().find_map(|l| l.strip_prefix(tag))?.trim().trim_start_matches('"');
        let name = match l.strip_prefix('[') {
            Some(r) => r.split(']').next().unwrap_or(""),
            None => l.split(['/', ':', '"']).next().unwrap_or("").split(" at ").next().unwrap_or(""),
        };
        Some(name.trim().to_string())
    };
    ["TEXEDF ", "TEXEDB ", "TEXEDI ", "TEXEDZ ", "TEXEDS "].iter().map(|t| one(t).unwrap_or_default()).collect()
}

impl LineMap {
    pub fn file_idx(&mut self, rel: &str) -> u16 {
        if let Some(k) = self.files.iter().position(|f| f == rel) {
            return k as u16;
        }
        self.files.push(rel.to_string());
        (self.files.len() - 1) as u16
    }
    /// Acrescenta `text` (vindo de `file`, a partir da linha `line`) à saída.
    pub fn emit(&mut self, out: &mut String, text: &str, file: u16, mut line: u32) {
        for ch in text.chars() {
            if out.is_empty() || out.ends_with('\n') {
                self.lines.push((file, line));
            }
            out.push(ch);
            if ch == '\n' {
                line += 1;
            }
        }
    }
}

#[derive(Clone, Copy, serde::Serialize)]
pub struct Rect {
    pub p: u16,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

pub struct Job {
    pub main: String,
    pub main_dir: PathBuf,
    pub text: String,
    pub map: LineMap,
    pub snapshots: HashMap<String, String>,
}

pub struct BuildResult {
    pub seq: u64,
    pub main: String,
    pub pdf: PathBuf,
    pub pages: usize,
    pub page_w: f32,
    pub page_h: f32,
    /// rel -> linha -> retângulos
    pub hits: HashMap<String, HashMap<u32, Vec<Rect>>>,
    /// rel -> linha -> linhas de base impressas (página, y em meio bp)
    pub bases: Bases,
    pub snapshots: HashMap<String, String>,
    pub ms: u128,
    pub geom: Option<Geom>,
    /// \label -> número ("fig:cap03-gota" -> "1.1"), do .aux
    pub labels: HashMap<String, String>,
    /// \label -> printed page
    pub label_pages: HashMap<String, String>,
    /// \bibitem key -> what \cite prints
    pub cites: HashMap<String, String>,
    /// table of contents: (level, number, title)
    pub toc: Vec<(String, String, String)>,
    pub fonts: Vec<String>,
    /// rel -> line -> boxes and rules of any size (to cut a block out of the PDF)
    pub full: HashMap<String, HashMap<u32, Vec<Rect>>>,
    pub lists: Lists,
    pub images: Vec<Img>,
}

/// Contents of the consecutive `{..}` groups at the start of `s`.
fn groups(s: &str) -> Vec<&str> {
    let p = crate::latex::P::new(s);
    let (mut out, mut i) = (vec![], 0);
    while s[i..].starts_with('{') {
        let Some(e) = p.match_brace(i, s.len()) else { break };
        out.push(&s[i + 1..e - 1]);
        i = e;
    }
    out
}

fn aux_pages(aux: &str) -> HashMap<String, String> {
    aux.lines()
        .filter_map(|l| {
            let g = groups(l.strip_prefix("\\newlabel")?);
            Some((g.first()?.to_string(), groups(g.get(1)?).get(1)?.to_string()))
        })
        .collect()
}

fn aux_cites(aux: &str) -> HashMap<String, String> {
    aux.lines()
        .filter_map(|l| {
            let g = groups(l.strip_prefix("\\bibcite")?);
            let v = g.get(1)?;
            // natbib: {{1}{2020}{Author}{}}
            Some((g[0].to_string(), groups(v).first().unwrap_or(v).to_string()))
        })
        .collect()
}

fn aux_toc(aux: &str) -> Vec<(String, String, String)> {
    let mut out = vec![];
    for l in aux.lines() {
        // table of contents, list of figures and list of tables
        let Some(r) = ["toc", "lof", "lot"].iter().find_map(|k| l.strip_prefix(&format!("\\@writefile{{{}}}{{\\contentsline ", k))) else { continue };
        let g = groups(r);
        if g.len() < 2 {
            continue;
        }
        let (num, title) = match g[1].strip_prefix("\\numberline ") {
            Some(t) => {
                let n = groups(t).first().copied().unwrap_or("");
                (n, &t[(n.len() + 2).min(t.len())..])
            }
            None => ("", g[1]),
        };
        out.push((g[0].to_string(), num.to_string(), title.to_string()));
    }
    out
}

fn aux_labels(aux: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for l in aux.lines() {
        let Some(r) = l.strip_prefix("\\newlabel{") else { continue };
        let Some(e) = r.find("}{{") else { continue };
        let name = &r[..e];
        let rest = &r[e + 3..];
        let Some(n) = rest.find('}') else { continue };
        out.insert(name.to_string(), rest[..n].to_string());
    }
    out
}

#[derive(Clone, serde::Serialize)]
pub struct BuildError {
    pub rel: Option<String>,
    pub line: Option<u32>,
    pub msg: String,
}

#[derive(Default)]
pub struct Slot {
    pub running: bool,
    pub pending: Option<Job>,
    pub last_text: String,
    pub seq: u64,
    pub ok: Option<Arc<BuildResult>>,
    pub errors: Vec<BuildError>,
    pub failed_seq: u64,
    pub log: String,
}

pub type Bases = HashMap<String, HashMap<u32, Vec<(u16, i32)>>>;

pub type Builds = Arc<Mutex<HashMap<String, Slot>>>;

pub fn tectonic() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("TEX_EDITOR_TECTONIC") {
        return Some(PathBuf::from(p));
    }
    let exe = if cfg!(windows) { "tectonic.exe" } else { "tectonic" };
    if let Ok(path) = std::env::var("PATH") {
        let sep = if cfg!(windows) { ';' } else { ':' };
        for d in path.split(sep) {
            let p = Path::new(d).join(exe);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    let home = std::env::var("HOME").unwrap_or_default();
    let p = Path::new(&home).join(".local/bin").join(exe);
    p.is_file().then_some(p)
}

/// Pasta temporária da compilação. Leva um resumo da pasta do projeto no
/// nome: `pas1/main.tex` e `pas2/main.tex`, abertos em janelas diferentes,
/// não podem escrever na mesma pasta.
fn build_dir(job: &Job) -> PathBuf {
    use std::hash::{Hash, Hasher};
    let safe: String = job.main.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    job.main_dir.hash(&mut h);
    std::env::temp_dir().join("tex-editor-build").join(format!("{}-{:08x}", safe, h.finish() as u32))
}

/// Uma compilação interrompida no meio (Ctrl+C no editor, queda de energia)
/// pode deixar `.aux`/`.out`/`.toc` cortados, e toda compilação seguinte
/// morre ao ler esses arquivos. A marca fica na pasta enquanto o compilador
/// roda; se ela ainda estiver lá no começo, os intermediários vão embora.
fn clean_if_interrupted(dir: &Path) {
    let mark = dir.join("compilando");
    if mark.exists() {
        if let Ok(rd) = std::fs::read_dir(dir) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                if n.starts_with(&format!("{}.", JOB)) {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
    }
    let _ = std::fs::write(&mark, "");
}

/// Coloca o trabalho na fila do arquivo principal; dispara se estiver livre.
pub fn submit(builds: &Builds, job: Job) {
    let mut g = builds.lock().unwrap();
    let slot = g.entry(job.main.clone()).or_default();
    if slot.last_text == job.text && slot.pending.is_none() {
        return;
    }
    if slot.running {
        slot.pending = Some(job);
        return;
    }
    slot.running = true;
    slot.last_text = job.text.clone();
    slot.seq += 1;
    let seq = slot.seq;
    drop(g);
    spawn(builds.clone(), job, seq);
}

fn spawn(builds: Builds, job: Job, seq: u64) {
    std::thread::spawn(move || {
        let main = job.main.clone();
        let res = run(&job, seq);
        let mut g = builds.lock().unwrap();
        let slot = g.entry(main.clone()).or_default();
        match res {
            Ok((r, log)) => {
                slot.ok = Some(Arc::new(r));
                slot.errors.clear();
                slot.log = log;
            }
            Err((errs, log)) => {
                slot.errors = errs;
                slot.failed_seq = seq;
                slot.log = log;
            }
        }
        if let Some(next) = slot.pending.take() {
            if next.text != slot.last_text {
                slot.last_text = next.text.clone();
                slot.seq += 1;
                let s2 = slot.seq;
                drop(g);
                spawn(builds, next, s2);
                return;
            }
        }
        slot.running = false;
    });
}

fn run(job: &Job, seq: u64) -> Result<(BuildResult, String), (Vec<BuildError>, String)> {
    let t0 = Instant::now();
    let Some(tec) = tectonic() else {
        return Err((vec![BuildError { rel: None, line: None, msg: "O tectonic não foi encontrado. Instale com: curl --proto '=https' --tlsv1.2 -fsSL https://drop-sh.fullyjustified.net | sh  (e mova para ~/.local/bin)".into() }], String::new()));
    };
    let dir = build_dir(job);
    let _ = std::fs::create_dir_all(&dir);
    clean_if_interrupted(&dir);
    let tex = job_file(&dir, "tex");
    if let Err(e) = std::fs::write(&tex, &job.text) {
        return Err((vec![BuildError { rel: None, line: None, msg: e.to_string() }], String::new()));
    }
    let out = Command::new(&tec)
        .current_dir(&dir)
        .args(["-X", "compile", "--synctex", "--keep-intermediates", "--keep-logs", "-Z"])
        .arg(format!("search-path={}", job.main_dir.display()))
        .arg("--outdir")
        .arg(&dir)
        .arg(format!("{}.tex", JOB))
        .output();
    let _ = std::fs::remove_file(dir.join("compilando"));
    let out = match out {
        Ok(o) => o,
        Err(e) => return Err((vec![BuildError { rel: None, line: None, msg: format!("Não consegui rodar o tectonic: {}", e) }], String::new())),
    };
    let mut log = String::from_utf8_lossy(&out.stdout).to_string();
    log.push_str(&String::from_utf8_lossy(&out.stderr));
    if !out.status.success() {
        return Err((parse_errors(&log, &dir, &job.map), tail(&log)));
    }
    let pdf_src = job_file(&dir, "pdf");
    let pdf = dir.join(format!("out-{}.pdf", seq));
    // mantém só o PDF atual e o anterior (o navegador pode estar lendo)
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if let Some(k) = n.strip_prefix("out-").and_then(|r| r.strip_suffix(".pdf")).and_then(|r| r.parse::<u64>().ok()) {
                if k + 1 < seq {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
    }
    if std::fs::copy(&pdf_src, &pdf).is_err() {
        return Err((vec![BuildError { rel: None, line: None, msg: "A compilação não gerou PDF.".into() }], tail(&log)));
    }
    let geom = geom_of(&std::fs::read_to_string(job_file(&dir, "log")).unwrap_or_default()).or_else(|| geom_of(&log));
    // o tamanho do papel vem do LaTeX (o /MediaBox costuma estar comprimido)
    let (page_w, page_h) = match geom {
        Some(g) if g.pw > 0.0 => (g.pw * 72.0 / 72.27, g.ph * 72.0 / 72.27),
        _ => media_box(&pdf).unwrap_or((595.0, 842.0)),
    };
    // cabeçalho e rodapé ficam de fora: só a mancha de texto conta
    let cuts = match geom {
        Some(g) => ((g.top - 2.0) * 72.0 / 72.27, (g.top + g.th) * 72.0 / 72.27 + 8.0),
        None => (page_h * 0.075, page_h * 0.925),
    };
    let (pages, hits, bases, full, lists) = synctex(&job_file(&dir, "synctex.gz"), &job.map, cuts).unwrap_or_default();
    let aux = std::fs::read_to_string(job_file(&dir, "aux")).unwrap_or_default();
    let texlog = std::fs::read(job_file(&dir, "log")).map(|b| String::from_utf8_lossy(&b).to_string()).unwrap_or_default();
    Ok((
        BuildResult { seq, main: job.main.clone(), pdf, pages, page_w, page_h, hits, bases, snapshots: job.snapshots.clone(), ms: t0.elapsed().as_millis(), geom, labels: aux_labels(&aux), label_pages: aux_pages(&aux), cites: aux_cites(&aux), toc: aux_toc(&aux), fonts: page_fonts(fonts_of(&texlog), &job.main_dir), full, lists, images: images_of(&std::fs::read_to_string(job_file(&dir, "img")).unwrap_or_default(), page_h, 0) },
        tail(&log),
    ))
}

fn tail(s: &str) -> String {
    let lines: Vec<&str> = s.lines().filter(|l| !l.starts_with("note: download")).collect();
    lines[lines.len().saturating_sub(40)..].join("\n")
}

fn parse_errors(log: &str, dir: &Path, map: &LineMap) -> Vec<BuildError> {
    // o .log do TeX tem "! Mensagem" seguido de "l.123 ..."
    let mut out = vec![];
    let texlog = std::fs::read_to_string(job_file(dir, "log")).unwrap_or_default();
    let lines: Vec<&str> = texlog.lines().collect();
    let mut i = 0;
    while i < lines.len() && out.len() < 20 {
        if let Some(msg) = lines[i].strip_prefix("! ") {
            let mut line = None;
            for l in lines.iter().skip(i + 1).take(12) {
                if let Some(r) = l.strip_prefix("l.") {
                    line = r.split(|c: char| !c.is_ascii_digit()).next().and_then(|n| n.parse::<usize>().ok());
                    break;
                }
            }
            let (rel, sl) = match line.and_then(|l| map.lines.get(l.saturating_sub(1))) {
                Some(&(f, l)) if f != NO_FILE => (map.files.get(f as usize).cloned(), Some(l)),
                _ => (None, None),
            };
            // o tectonic repete o "! " e o LaTeX dobra o ponto final ("! ! LaTeX Error: ... not found..")
            let msg = msg.trim_start_matches("! ").trim_end_matches('.');
            out.push(BuildError { rel, line: sl, msg: msg.to_string() });
        }
        i += 1;
    }
    if out.is_empty() {
        for l in log.lines().filter(|l| l.starts_with("error")) {
            out.push(BuildError { rel: None, line: None, msg: l.to_string() });
        }
    }
    if out.is_empty() {
        out.push(BuildError { rel: None, line: None, msg: "A compilação falhou (veja o registro).".into() });
    }
    out
}

fn media_box(pdf: &Path) -> Option<(f32, f32)> {
    let mut f = std::fs::File::open(pdf).ok()?;
    let mut buf = vec![0u8; 400_000];
    let n = f.read(&mut buf).ok()?;
    let s = String::from_utf8_lossy(&buf[..n]);
    let k = s.find("/MediaBox")?;
    let r = &s[k + 9..];
    let a = r.find('[')? + 1;
    let b = r.find(']')?;
    let v: Vec<f32> = r[a..b].split_whitespace().filter_map(|x| x.parse().ok()).collect();
    (v.len() == 4).then(|| (v[2] - v[0], v[3] - v[1]))
}

const SP_TO_BP: f32 = 72.0 / 72.27 / 65536.0;

type LineRects = HashMap<String, HashMap<u32, Vec<Rect>>>;
/// Lines of the .toc, .lof, .lot and .bbl on each page: extension -> one rectangle per page.
pub type Lists = HashMap<String, Vec<Rect>>;
type Synctex = (usize, LineRects, Bases, LineRects, Lists);

/// Lê o .synctex.gz e devolve (nº de páginas, rel -> linha -> retângulos).
fn synctex(path: &Path, map: &LineMap, cuts: (f32, f32)) -> Option<Synctex> {
    let f = std::fs::File::open(path).ok()?;
    let mut s = String::new();
    flate2::read::GzDecoder::new(f).read_to_string(&mut s).ok()?;
    let mut main_tag = None;
    let mut unit = 1.0f32;
    let mut out: HashMap<String, HashMap<u32, Vec<Rect>>> = HashMap::new();
    let mut bases: Bases = HashMap::new();
    let mut full: LineRects = HashMap::new();
    let mut lists: Lists = HashMap::new();
    let mut list_tags: HashMap<u32, &str> = HashMap::new();
    // in long documents tectonic leaves the names of these files empty: they are
    // told apart by the order in which they are printed
    let mut unnamed: std::collections::HashSet<u32> = Default::default();
    let mut waiting: Vec<(&str, u32)> = ["bbl", "lot", "lof", "toc"]
        .into_iter()
        .filter_map(|e| Some((e, std::fs::read(path.with_file_name(format!("{}.{}", JOB, e))).ok()?.split(|&c| c == b'\n').count() as u32)))
        .filter(|w| w.1 > 1)
        .collect();
    let mut page = 0u16;
    let mut pages = 0usize;
    let (top_cut, bot_cut) = cuts;
    for l in s.lines() {
        if let Some(r) = l.strip_prefix("Input:") {
            if let Some((tag, p)) = r.split_once(':') {
                if p.ends_with(&format!("{}.tex", JOB)) && main_tag.is_none() {
                    main_tag = tag.parse::<u32>().ok();
                }
                if let (Some(e), Ok(t)) = (["toc", "lof", "lot", "bbl"].iter().find(|e| p.ends_with(&format!("{}.{}", JOB, e))), tag.parse::<u32>()) {
                    list_tags.insert(t, e);
                    waiting.retain(|w| w.0 != *e);
                }
                if let (true, Ok(t)) = (p.is_empty(), tag.parse::<u32>()) {
                    unnamed.insert(t);
                }
            }
            continue;
        }
        if let Some(u) = l.strip_prefix("Unit:") {
            unit = u.trim().parse().unwrap_or(1.0);
            continue;
        }
        let b = l.as_bytes();
        if b.is_empty() {
            continue;
        }
        if b[0] == b'{' {
            page = l[1..].parse().unwrap_or(0);
            pages = pages.max(page as usize);
            continue;
        }
        let t = b[0];
        if !matches!(t, b'(' | b'g' | b'k' | b'x' | b'$' | b'h' | b'[' | b'v' | b'r') {
            continue;
        }
        let mut parts = l[1..].split(':');
        let (Some(a), Some(p)) = (parts.next(), parts.next()) else { continue };
        let p2 = parts.next().unwrap_or("");
        let mut tl = a.split(',');
        let tag: u32 = tl.next().and_then(|x| x.parse().ok()).unwrap_or(0);
        let line: u32 = tl.next().and_then(|x| x.parse().ok()).unwrap_or(0);
        if t == b'(' && line > 0 && unnamed.contains(&tag) {
            let n = |s: &str, k: usize| s.split(',').nth(k).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0) * unit * SP_TO_BP;
            let (y, w, h) = (n(p, 1), n(p2, 0), n(p2, 1) + n(p2, 2));
            // covers and headers also leave boxes of other unnamed files behind
            if w > 100.0 && h > 0.2 && h < 60.0 && y > top_cut && y < bot_cut && waiting.last().map_or(false, |l| line <= l.1) {
                unnamed.remove(&tag);
                list_tags.insert(tag, waiting.pop().unwrap().0);
            }
        }
        if let (Some(e), b'(') = (list_tags.get(&tag), t) {
            let n = |s: &str| s.split(',').filter_map(|v| v.parse::<f32>().ok()).map(|v| v * unit * SP_TO_BP).collect::<Vec<_>>();
            if let ([x, y], [w, h, d]) = (&n(p)[..], &n(p2)[..]) {
                if *w > 0.5 && h + d < 60.0 && *y > top_cut && *y < bot_cut {
                    let v = lists.entry(e.to_string()).or_default();
                    match v.iter_mut().find(|q| q.p == page) {
                        Some(q) => *q = Rect { p: page, x0: q.x0.min(*x), y0: q.y0.min(y - h), x1: q.x1.max(x + w), y1: q.y1.max(y + d) },
                        None => v.push(Rect { p: page, x0: *x, y0: y - h, x1: x + w, y1: y + d }),
                    }
                }
            }
            continue;
        }
        if Some(tag) != main_tag || line == 0 {
            continue;
        }
        let mut xy = p.split(',');
        let x: f32 = xy.next().and_then(|v| v.parse().ok()).unwrap_or(0.0) * unit * SP_TO_BP;
        let y: f32 = xy.next().and_then(|v| v.parse().ok()).unwrap_or(0.0) * unit * SP_TO_BP;
        if matches!(t, b'(' | b'h' | b'[' | b'v' | b'r') {
            let whd: Vec<f32> = p2.split(',').filter_map(|v| v.parse::<f32>().ok()).map(|v| v * unit * SP_TO_BP).collect();
            if let [w, h, d] = whd[..] {
                // the box of the whole page is recorded at whatever line ended it
                if w > 0.5 && h + d > 0.2 && h + d < (bot_cut - top_cut) * 0.93 && y - h > top_cut - 3.0 && y + d < bot_cut + 3.0 {
                    if let Some(&(f, sl)) = map.lines.get(line as usize - 1).filter(|x| x.0 != NO_FILE) {
                        let r = Rect { p: page, x0: x, y0: y - h, x1: x + w, y1: y + d };
                        let v = full.entry(map.files[f as usize].clone()).or_default().entry(sl).or_default();
                        match v.iter_mut().find(|q| q.p == page) {
                            Some(q) => *q = Rect { p: page, x0: q.x0.min(r.x0), y0: q.y0.min(r.y0), x1: q.x1.max(r.x1), y1: q.y1.max(r.y1) },
                            None => v.push(r),
                        }
                    }
                }
            }
            if !matches!(t, b'(' | b'h') {
                continue;
            }
        }
        let (mut x1, mut y0, mut y1) = (x + 2.0, y - 8.0, y + 2.5);
        if t == b'(' || t == b'h' {
            let whd: Vec<f32> = p2.split(',').filter_map(|v| v.parse().ok()).collect();
            if whd.len() == 3 {
                let (w, h, d) = (whd[0] * unit * SP_TO_BP, whd[1] * unit * SP_TO_BP, whd[2] * unit * SP_TO_BP);
                if w <= 0.5 || h + d > 40.0 {
                    continue;
                }
                x1 = x + w;
                y0 = y - h;
                y1 = y + d;
            }
        }
        if y < top_cut || y > bot_cut {
            continue;
        }
        let Some(&(f, sl)) = map.lines.get(line as usize - 1) else { continue };
        if f == NO_FILE {
            continue;
        }
        let rel = &map.files[f as usize];
        // cola, kern e matemática ficam na linha de base: uma por linha impressa
        if matches!(t, b'g' | b'k' | b'x' | b'$') {
            let key = (page, (y * 2.0).round() as i32);
            let bv = bases.entry(rel.clone()).or_default().entry(sl).or_default();
            if !bv.contains(&key) {
                bv.push(key);
            }
        }
        let v = out.entry(rel.clone()).or_default().entry(sl).or_default();
        // junta com o último retângulo da mesma linha/página quando se tocam
        if let Some(last) = v.last_mut() {
            if last.p == page && y0 < last.y1 + 3.0 && y1 > last.y0 - 3.0 {
                last.x0 = last.x0.min(x);
                last.x1 = last.x1.max(x1);
                last.y0 = last.y0.min(y0);
                last.y1 = last.y1.max(y1);
                continue;
            }
        }
        v.push(Rect { p: page, x0: x, y0, x1, y1 });
    }
    Some((pages, out, bases, full, lists))
}

/// Retângulos (um por página) de cada faixa de linhas [l0, l1].
pub fn rects_for(hits: &HashMap<u32, Vec<Rect>>, l0: u32, l1: u32) -> Vec<Rect> {
    let mut per: Vec<Rect> = vec![];
    for l in l0..=l1 {
        if let Some(v) = hits.get(&l) {
            for r in v {
                match per.iter_mut().find(|x| x.p == r.p) {
                    Some(x) => {
                        x.x0 = x.x0.min(r.x0);
                        x.y0 = x.y0.min(r.y0);
                        x.x1 = x.x1.max(r.x1);
                        x.y1 = x.y1.max(r.y1);
                    }
                    None => per.push(*r),
                }
            }
        }
    }
    per.sort_by_key(|r| r.p);
    per
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aux_file() {
        let aux = "\\newlabel{sec:a}{{2.1}{5}{T {x}}{section.2.1}{}}\n\\bibcite{k1}{3}\n\\bibcite{k2}{{7}{2020}{{Au}}{}}\n\\@writefile{toc}{\\contentsline {section}{\\numberline {2.1}Um {b}}{5}{section.2.1}\\protected@file@percent }\n\\@writefile{toc}{\\contentsline {section}{Livre}{6}{x}\\protected@file@percent }\n";
        assert_eq!(aux_labels(aux)["sec:a"], "2.1");
        assert_eq!(aux_pages(aux)["sec:a"], "5");
        assert_eq!((aux_cites(aux)["k1"].as_str(), aux_cites(aux)["k2"].as_str()), ("3", "7"));
        assert_eq!(aux_toc(aux), [("section".into(), "2.1".into(), "Um {b}".into()), ("section".to_string(), String::new(), "Livre".to_string())]);
    }

    #[test]
    fn font_names() {
        let log = "TEXEDF \"[lmsans10-regular]:mapping=tex-text;\" at 10.0pt\nTEXEDB \"Helvetica Neue/B:mapping=tex-text;\" at 9pt\nTEXEDI cmti10 at 11pt\n";
        assert_eq!(fonts_of(log), ["lmsans10-regular", "Helvetica Neue", "cmti10", "", ""]);
        let log = "TEXEDF \"[../fontes/tex-gyre-heros/texgyreheros-regular.otf]/OT:script=latn;\" at 10.0pt\n";
        assert_eq!(fonts_of(log)[0], "../fontes/tex-gyre-heros/texgyreheros-regular.otf");
        assert_eq!(page_fonts(fonts_of(log), Path::new("/nao/existe"))[0], "texgyreheros-regular");
    }
}
