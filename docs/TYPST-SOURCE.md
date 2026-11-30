# Editing Typst source

Choose **Typst** or **Split** at the bottom of the window to edit the source.
The source initially comes from the graphical document. Opening a `.typ` file
keeps its exact original source, including comments and whitespace.

Generated source includes explicit line spacing, before/after spacing and
nonzero blank-paragraph heights. Its line boxes use font-independent em edges,
so editing only a font family preserves vertical spacing. Different character
widths can still change line wrapping. Missing spacing rules in existing
Impress-generated drafts are restored automatically when opening or editing
them, preserving source text and explicit spacing overrides. Regeneration is
not required. Independently authored `.typ` files retain their own defaults.

**Compile** shows a rendered Typst preview beside the code. **Auto-compile**
updates it after a short typing pause; turn this off for manual compilation.
Syntax errors appear below the code, and the last successful preview remains
visible while you correct them. Use the arrows beneath the preview to change
pages. Relative image and include paths resolve from the current file's folder.

Source edits belong to the document and participate in Undo/Redo. Switching
views or refreshing the interface does not replace them. Save as `.typ` to keep
the exact code, or `.impress` to retain both the code and graphical document.
Saving a source draft to another document format is blocked to prevent losing
it. A normal Save from an existing DOCX offers a `.typ` filename instead.

The Typst preview is read-only; edit its code in the adjacent source pane.
Click preview text to inspect its compiled font family, size, color, bold,
italic, underline and highlight in the ribbon. Local overrides remain local:
a global 20 pt rule does not override a nested 12 pt rule. Mixed or unavailable
settings are cleared, and graphical formatting commands remain unavailable.
While an edited source is active, Graphical view shows its compiled preview
with the code pane hidden. It does not silently revert to the original text.
Arbitrary Typst is not converted into graphical paragraphs. The original
semantic document is retained separately; the existing graphical PDF/print
commands still operate on that representation. **Regenerate source** explicitly replaces the code
with a new export from the graphical document, after confirmation; Undo can
restore the previous draft.

Click the magnifying glass beside the source pane's close button to open code
Find/Replace. Ctrl+F opens Find and Ctrl+H focuses replacement. Previous/Next
wrap through literal Unicode matches. Match case and Whole words are optional;
replacement text is literal and an empty replacement deletes matches. Replace
All changes the code in one undoable transaction and refreshes its preview.
Escape closes search and returns to the code. These controls do not search or
replace the graphical document.
