# tex-editor

A visual (Word-like) editor for `.tex` files. You edit the formatted text
and the editor writes it back to the `.tex`, changing **only** the
characters you changed. The rest of the file stays identical, byte for
byte: comments, line breaks, `\,`, `---`, CRLF.

## Usage

```bash
tex-editor path/to/project            # a folder
tex-editor path/to/project/main.tex   # a single file
```

The command opens the browser at `http://localhost:7357` (on Windows/WSL,
an Edge window in app mode; on Linux, `xdg-open`).
Options: `--no-open` (don't open a window), `TEX_EDITOR_PORT=8000` (another
port), `--design NAME` (open with that design, see below). The process keeps
running in the terminal; Ctrl+C stops it.

### Designs

A project can offer several layouts for the same files. Put a
`tex-editor.json` in the project folder:

```json
{
  "default": "V6",
  "designs": [
    { "name": "Standard", "template": "designs/standard.tex" },
    { "name": "V6", "template": "designs/v6.tex" }
  ]
}
```

Each template is a whole `.tex` document with `\input{%FILE%}` where the
open file goes (`%FILE%` is its path from the folder of `tex-editor.json`,
without `.tex`; `%NAME%` is just its name). It compiles from that folder.
The **Design** selector in the toolbar switches between them (and still
lists the main files that include the open file); `--design v6` picks one at
start. Files that have their own `\documentclass` keep compiling themselves.
You always edit the original file: the design only changes how it is
compiled and drawn.

### Projects

The same `tex-editor.json` can list projects: books made from a main file.

```json
"projetos": [
  { "nome": "Volume 1", "conteudo": "main-vol1.tex", "design": "V6",
    "vars": { "VOLUME": "1" } }
]
```

Opening the folder opens the first project (or `--projeto "Volume 1"`). The
side bar then lists only what the body of that main file includes, in book
order, grouped by part and named by each chapter's title; the preamble,
wrappers and generated files stay out of it. The selector at the top of the
side bar switches projects, or shows **All files**. The project sets the
design, and its `vars` fill `%VOLUME%` and the like in the design templates.

## What you can do

| Action | How |
|---|---|
| Edit text | click and type (quotes become ``…'' automatically) |
| Bold / italic / underline | Ctrl+B / Ctrl+I / Ctrl+U |
| Superscript / subscript | Ctrl+Shift+= / Ctrl+= |
| New paragraph or new `\item` | Enter |
| Join with the previous one | Backspace at the start |
| Formula | click it (visual editor) or Ctrl+M to insert |
| Box title | click the title and type |
| Footnote | click its number |
| Heading / section | style selector in the toolbar |
| Tables, drawings | double-click opens the **Source** panel at that passage |
| Room for the editor or the PDF | drag the divider between them (or ←/→ with it focused; double-click resets) |
| Undo / redo | Ctrl+Z / Ctrl+Y |
| Source side by side | **Source** button (also lets you edit the whole source) |
| See what changed | **Changes** button |
| Save | Ctrl+S |
| Save as | Ctrl+Shift+S (a copy or a complete `.tex`, see below) |
| Hidden codes | **¶** button (comments, `\label`, `\noindent`…) |

**The page never shows LaTeX code.** Code lives only in the **Source** panel
and in the **¶** mode. Macros from the preamble are expanded and drawn, with
their text editable in place. What HTML can't reproduce (tables, TikZ) is cut
out of the compiled PDF; until the first compilation, a neutral placeholder
stands there. Formulas the visual editor can't write back unchanged (siunitx,
aligned environments) open in the Source panel instead.

Boxes, headings, macros and colors come from the main file that includes the
document, and from the files it includes.

## Page layout

### The editor is the page

The editor compiles the document with **tectonic** and draws the text the
way it comes out in the PDF:

- **LaTeX's own measurements:** text width, font size, line spacing,
  paragraph indent and margins come from the compilation (the editor adds a
  line that writes these values to the `.log`). When the document's font is
  in the tectonic cache, the editor uses the same font as the PDF, and lines
  almost always break in the same places.
- **End of each page:** a band shows where the page ends, even in the middle
  of a paragraph, with the leftover blank space drawn to scale ("4.1 cm free
  at the end of page 6"), the margin, the page number and the start of the
  next page.
- **Where each page starts:** the editor reads the first line of each PDF
  page with pdf.js and finds it in the text. Until that is available, it
  uses SyncTeX. Pages with only figures, or that come from another file, are
  marked on the band.
- **Floating figures** are shown on the page and at the height where LaTeX
  placed them in the PDF. If LaTeX groups figures on a page without text,
  that page appears in the editor too.
- **Preamble styles:** boxes (`\newtcolorbox`), headings (`\titleformat`)
  and commands that open a labeled paragraph are shown with the colors,
  sizes and labels defined there.
- **Zoom:** − / + and **Fit** buttons in the toolbar. The **PDF** button
  shows the real PDF alongside, for checking only. Images appear there as
  empty frames, because compilation skips them to be faster
  (`TEX_EDITOR_FULL_PDF=1` includes them).

Compilation only happens when you ask for it: the **▶ Compile** button (or
F5). It is gray when the PDF matches the text and green when there are
changes. Nothing is written to disk for this: the editor compiles the
on-screen version in a temporary folder.

Hovering a block shows its size on the page in cm ("16.0 × 14.2 cm").
Captions show the figure number ("Figura 1.1:", in the document's language),
read from the `.aux` of the last compilation. Text that isn't printed in the
PDF isn't shown.

### Properties bar

Click a block (or the **⠿** grip to its left), or put the caret in the text,
and the bar under the main toolbar shows the block and the page it is on:

| Control | What it does in LaTeX |
|---|---|
| Font A− / A+ / size | wraps the block in `\begin{small}` … `\end{small}` (or `footnotesize`, `large`…); "normal" removes it |
| Align | `\begin{raggedright}`, `centering`, `raggedleft`; "justified" removes it |
| Width (block) | puts the block in a `minipage` of the chosen width; 100% undoes it |
| Width (image) | optional argument of the image macro |
| Image left / center / right | puts the image in a `minipage` of its width, aligned |
| Pin here / Let it float | swaps `\imagem` (floating) for `\imagemH` (fixed) and back, when the preamble defines both |
| Space before / after | `\vspace{0.5\baselineskip}` before or after; negative tightens |
| ↑ ↓ (or Alt+↑ / Alt+↓) | moves the block up or down one place |
| ◂ p. / p. ▸ | moves the block to the previous or next page |
| New page before | `\newpage` before the block |
| With next / with previous | puts the two blocks side by side in columns |
| Swap sides, + Column, Equal, Take out of column, Undo columns | edit the column row |
| Duplicate, Source, Delete | also Delete on a block with no text selected |

The font and alignment layers are standard LaTeX environments, with no new
package:

```latex
\begin{centering}
\begin{small}
Block text.

\end{small}

\end{centering}
```

### Dragging

Drag a block's **⠿** grip:

- before or after another block, including into and out of boxes and
  columns;
- to the right or left edge of a block, and the two end up side by side;
- to the **free space at the end of a page**, which is highlighted. If the
  block doesn't fit there, LaTeX moves it to the next page, and the editor
  shows that on the next compilation.

Near the edge of the window the page scrolls by itself, faster the closer
you get. The divider between columns and the blue corner of an image can
also be dragged.

### Vertical space

An empty line doesn't exist in LaTeX, so the editor doesn't pretend it does:
Enter on an empty line creates `\vspace{\baselineskip}`, and each further
Enter adds one more line. The space is shown at the height it will have in
the PDF. To change it, drag its bottom edge or use − / + in the bar (¼ of a
line). Existing `\vspace`, `\medskip` and `\bigskip` in the file are shown
the same way.

### Columns and images

Columns become side-by-side `minipage`s:

```latex
\par\noindent
\begin{minipage}[t]{0.48\linewidth}
\vspace{0pt}

...
\end{minipage}\hfill
\begin{minipage}[t]{0.48\linewidth}
\vspace{0pt}

...
\end{minipage}\par
```

The `\vspace{0pt}` aligns the columns at the top. Inside a column or box,
`\imagem` becomes `\imagemH`, because LaTeX doesn't allow a floating figure
there.

The editor recognizes the image macros defined in the preamble (commands
that call `\includegraphics`). The first time you change an image's width,
it asks to change the macro's definition: the width becomes an optional
argument, and existing images keep their current width.

tectonic must be installed, in `~/.local/bin/tectonic` or at the path in the
`TEX_EDITOR_TECTONIC` variable. pdf.js, KaTeX and MathLive come from a CDN, so
the editor needs internet access.

## Files that include others (`\input`, `\include`)

Each `.tex` is edited on its own. A line `\input{chapters/ch01}` shows up as
an **Open** button. **Save writes every changed file**, because a layout
change may touch the preamble too. Files with pending changes are marked
with ● in the list.

**Save as** offers two options:

- **Copy of this file:** saves the file as is, with the `\input`s intact.
  They keep pointing to the same files. The editor switches to the copy,
  and the original stays as it was on disk.
- **Complete .tex file:** replaces each `\input` and `\include` with the
  file's content, recursively, and saves a single `.tex` with
  `% ===== start of … =====` and `% ===== end of … =====` markers. Paths are
  resolved the way LaTeX does, from the main file's folder. An `\include`
  gets the `\clearpage`s LaTeX would add. Unsaved edits go in as they are in
  the editor. Use it on the main file, the one with `\documentclass`, to get
  a `.tex` that compiles on its own.

Limits of the complete `.tex`:
- Images, `.sty` and `.bib` files aren't copied. Save in the same folder as
  the original so the paths keep working.
- An `\input` inside a macro isn't expanded, because it depends on
  conditions evaluated at compile time.
- Circular inclusions and missing files are listed in the warning.

## Safety

- On opening, each fragment is rebuilt from the model and compared with the
  original. A fragment that doesn't match is "locked" and can only be edited
  as code.
- On the first save of each file, the on-disk version goes to
  `~/.local/share/tex-editor/backups/`.
- If the file changes on disk (another editor, git), the editor reloads it
  by itself, or warns you when there are unsaved changes. When saving, it
  refuses to overwrite a newer version without confirmation.

To check fidelity on a whole folder (how many fragments would be locked):

```bash
tex-editor --check path/to/folder
```

## Building

```bash
cargo build --release          # binary in target/release/tex-editor
cargo install --path .         # installs into ~/.cargo/bin
cargo test
```

## How it works

- `src/latex.rs` splits the file into blocks that cover everything, with no
  gaps: paragraph, item, heading, environment, table, comment, command. Each
  displayed character keeps the source that produced it. When you edit, the
  new text is aligned with the old one (prefix, suffix and LCS), and only
  what changed is re-escaped.
- `src/styles.rs` reads box, heading and macro styles from the preamble.
- `src/main.rs` is a local HTTP server (`tiny_http`) holding each file's
  state and the undo history.
- `src/build.rs` flattens the main file with the on-screen versions,
  recording where each line came from. Then it compiles with tectonic in a
  thread and turns SyncTeX into rectangles per source line.
- `src/ops.rs` holds the layout operations on the source: moving, columns,
  widths, image alignment, page breaks and the optional width of image
  macros.
- `web/` is the interface. `app.js` handles editing; `texview.js`
  expands macros and draws them; `pages.js` the PDF, page view, page breaks
  and cut-outs; `layout.js` selection, the properties bar, the
  grip, dragging, columns and images. KaTeX (with mhchem), pdf.js and
  MathLive come from a CDN.
