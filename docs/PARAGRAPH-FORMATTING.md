# Formatting after Enter

Enter carries the current character formatting into a new blank paragraph:
font family, size, character style, emphasis, language and other direct run
properties. The blank keeps a semantic empty text run for its paragraph mark,
so moving away/back, repeated Enter, Undo/Redo and reopening do not reset it.
Inherited paragraph/character style sizes remain linked to their style; they
are not copied into fixed direct font-size overrides.

Splitting inside existing text retains the paragraph's current style and
paragraph properties. At the end, an explicitly configured following paragraph
style still applies (for example Heading 1 -> Normal); the new paragraph then
uses that style's formatting instead of stale heading typing overrides. The
active proofing language is retained independently of this style transition,
including a language inferred from Greek text. Blank paragraphs keep it for
subsequent typing and consecutive Enter presses. Imported DOCX default styles
are recognized by their role, even with localized names or custom style IDs;
their inherited English default does not suppress Greek detection. Direct
language choices and language-specific named styles remain authoritative.
Without a different following style, the current style and direct formatting
continue. The same split implementation is used in body text, tables,
headers/footers, text boxes and notes.

Empty-line layout and caret metrics use the retained size. Native files retain
the empty run; DOCX writes its properties as the standard paragraph mark
w:pPr/w:rPr and restores them on import. No visible placeholder character is
inserted into the document.

## Indent buttons

Choose **Layout → Paragraph → the small corner launcher** to change **Default
indent step**. Impress remembers the value for future documents and sessions;
the default is 5 mm. The Home ribbon's Increase/Decrease Indent buttons use
that distance. Existing paragraphs change only when an indent button is used.

Selected paragraphs keep their relative indentation and first-line/hanging
indents. Lists change one nesting level while moving by the chosen step, and
mixed selections handle list items and ordinary paragraphs together in one
undoable action. At the left margin, a group moves only as far as its least
indented paragraph, preserving the spacing between its nesting levels.

For exact paragraph indents, use the left/right fields in **Layout → Paragraph**
or the ruler markers. Style defaults are under **Modify Style → Format → Paragraph**.

Optical kerning uses outline spacing only at safe shaped-cluster boundaries,
without a script whitelist. Font shaping retains connected forms, combining
marks, ligatures and emoji clusters. The same safeguards apply in horizontal
right-to-left text. Metrics uses the font's GPOS/kern data, including compatible
adjacent runs separated by a formatting change; fonts can legitimately supply
no adjustment for a particular pair.
