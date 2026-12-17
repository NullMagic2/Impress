# Typography architecture

Impress's body-text renderer is designed around the same ideas that make TeX-family output attractive while using modern OpenType technology.

## Pipeline

1. **Resolve a font face** without putting platform font handles into the document model.
2. **Shape Unicode text with OpenType** using `rustybuzz`. GSUB/GPOS handles standard/contextual ligatures, kerning, combining-mark placement, script shaping, and font positioning.
3. **Compose the paragraph globally** with a Knuth–Plass-inspired line breaker rather than greedy word wrapping.
4. **Apply microtypography** during composition, including optical margin alignment and conservative glyph expansion.
5. **Convert shaped glyph IDs to vector outlines** while retaining fractional typographic coordinates.
6. **Place those outlines into the vector page scene.** The wxDragon canvas paints vector page commands rather than cached glyph/page bitmaps.
7. **Render equations separately through Typst.** Equations are semantic `EquationNode`s in `core`; Typst is their typesetting engine, not the storage format for the surrounding document.

## Managing fonts

On **Home**, open the font family dropdown and choose **Manage fonts…** at
the bottom. Search by family name or select **System** for installed and
bundled fonts, or **Local** for fonts you added to Impress. Select a style
and click the sample to try your own text. The size, kerning and ligature
controls affect only the preview.

Use **Add fonts…** to import one or more OTF or TTF files. Impress keeps
private copies in your user profile and makes them available immediately.
**Remove** deletes the local copies of all styles in the selected family
and leaves your original files intact. Restart Impress to pick up changes
made through your operating system's font installer.

**Hide from picker** keeps the family available to existing documents.
To bring it back, find it in the manager and select **Show in picker**.

## Using TeX fonts

Impress includes New Computer Modern via Typst alongside CMU Sans Serif, CMU Typewriter Text,
GFS Neohellenic, TeX Gyre Heros and TeX Gyre Termes.
For example, try **New Computer Modern** for body text, **CMU Sans Serif** for headings,
**GFS Neohellenic** for Greek or **CMU Typewriter Text** for code.
These fonts are private to Impress. No TeX installation or network connection
is required.

Search for “Arial”, “Gyre” or “Heros” in the ribbon. Selecting **Arial (Gyre)**
stores **TeX Gyre Heros** in documents and uses `#set text(font: "TeX Gyre Heros")`
in Typst. The bundled copy stays available when the system copy is removed.
Each family appears once. Microsoft Arial is a separate choice when available.
If Arial is missing, the visual editor can display Arial text using Heros while
keeping the original family name in the document. The visual editor uses
TeX Gyre Termes in the same way when Times New Roman is missing. Choose
**Times New Roman (Gyre)** to use **TeX Gyre Termes** for new text. The picker
omits plain Times New Roman even on computers with that font installed.

At startup Impress also looks for OpenType and TrueType fonts in the
`fonts/opentype` and `fonts/truetype` directories of common TeX Live and MiKTeX
installations and the user's `texmf` folder. For a custom installation, set
`TEXMFHOME`, `TEXMFLOCAL` or `TEXMFDIST` to an absolute TeX tree path before
starting Impress. Only literal directory paths are supported. For example,
`Latin Modern Roman` selects the 10-point design, while `Latin Modern Roman 12`
selects the 12-point design if available. Set the actual text size independently.

Impress uses its own layout engine and Typst preview. It does not execute
LaTeX macros or load legacy Type 1 or METAFONT files. When sharing documents
with other editors, use [font embedding](../FONT_EMBEDDING.md) where allowed.

## Current defaults

Normal prose enables kerning (`kern`), standard ligatures (`liga`), contextual ligatures (`clig`), contextual alternates (`calt`), and mark-to-base/mark-to-mark positioning (`mark`, `mkmk`) when the selected font provides them. Discretionary ligatures are opt-in.

Optical margin alignment is enabled by default. Punctuation can protrude slightly into the margin so visible text edges align more naturally.

Glyph expansion is intentionally conservative. The default maximum is approximately ±1.5%, allowing paragraph composition to reduce visibly loose or tight justified lines without obvious character distortion.

The document model stores typography intent rather than shaped glyph IDs or final positions. A saved document can therefore be laid out again when fonts, page geometry, or renderer capabilities change.

## Justified paragraphs

Impress plans line breaks across a paragraph. It compares alternatives
that leave tight, normal, loose or very loose spacing and penalizes abrupt
changes between neighboring lines. The first line uses its own available
width when an indent is present. A space at an automatic wrap keeps its
caret position but contributes no width or flexibility to the painted line.

The editor reshapes each chosen line and checks the result against the
available width. Slightly tightening spaces can keep the next word on the
line. Short final lines keep their natural spacing. For paragraphs over
512 layout tokens, tabs, drop-cap exclusions or varying widths around
floating objects, Impress uses a local fit to keep typing responsive.

## Vector text

Impress does not use a glyph texture atlas or complete page bitmap as its canonical rendered representation. Shaping produces glyph IDs and fractional advances; `render` retrieves their font outlines and stores Bézier geometry in the vector scene.

Zoom therefore transforms the same vector geometry rather than scaling a cached text bitmap. PDF/print exporters can consume the same vector layout path later.

For text below 36 device pixels per em, the canvas samples the ink within
each tile at twice the display resolution in both directions. It averages
coverage and raises the contrast of partially covered pixels at small sizes.
The adjustment fades out as the text gets larger. Shaping, caret positions
and PDF or print geometry remain independent of screen resolution.

## Implemented in paginated layout

The Knuth–Plass-inspired compositor, optical margin alignment, and conservative glyph expansion are now used by `layout` when building real page lines. Mixed-format text runs retain their own resolved character properties through composition, and inline Typst equations enter the same line breaker as baseline-aware atomic vector boxes. Paragraph preparation runs on the background multicore scheduler and emits source-aware vector text hit regions for caret/selection. Underlines are emitted as vector page geometry.

## Next typography work

- Knuth–Liang language-aware hyphenation.
- Per-font optical-margin profiles instead of the current conservative punctuation table.
- Optical-size (`opsz`) variable-font selection.
- Font fallback by script and missing glyph rather than by entire paragraph.
- Visual-line-aware vertical caret navigation and more advanced BiDi-aware source mapping.
- Per-font tuning of glyph-expansion limits and penalties.

These features belong to `typography` and `layout`, never to a DOCX/Typst/native format crate or the wxDragon GUI.

