# Impress

Impress is a desktop word processor for writing, formatting and printing documents. It combines a ribbon interface and paginated editing with an integrated Typst equation editor.

![Impress on Windows 11 with the unified title bar, Home ribbon and an empty document](docs/images/impress-empty-document.png)

## Features

- **Build structured documents.** Insert pictures, captions, shapes and text boxes, edit tables directly on the page, and add equations through the integrated editor.
- **Create and edit charts.** Choose **Insert → Chart** for nine chart types, sample data, spreadsheet paste and a live preview. Select a chart and choose **Edit chart** to change values, fields, labels and colors. Impress stores the data inside the chart image. DOCX readers display a picture, and Impress can edit it again while the image metadata is intact.
- **Control typography.** Choose from New Computer Modern, CMU Sans Serif, CMU Typewriter Text, GFS Neohellenic, TeX Gyre Heros, TeX Gyre Termes and installed fonts. Look for **Arial (Gyre)** and **Times New Roman (Gyre)** in the font picker. Adjust kerning and ligatures, check spelling in multiple languages, and optionally embed fonts when saving `.impress` or DOCX files.
- **Exchange files.** Open and save native `.impress`, DOCX, Word 97–2003 DOC, RTF and structured Typst documents. Import PDFs as editable content, export PDFs, and print.
- **Edit Typst source.** Use a live rendered preview, code Find/Replace, Undo/Redo, and formatting inspection alongside graphical editing.
- **Personalize the interface.** Choose Classic, Dark or System on the Theme tab, then choose separate interface and accent colors. Save up to 16 custom colors for reuse.
- **Keep working comfortably.** Open multiple documents in one window, return through Recent Files, and recover unsaved work.

Format support depends on the features used in a document. The [DOCX](docs/DOCX-COMPATIBILITY.md) and [DOC](docs/DOC-COMPATIBILITY.md) guides describe the supported structures and current limits.

## Get started

Choose the download for your system. These packages target 64-bit x86 (x64 / amd64).

| System | Download |
| --- | --- |
| Windows | [Portable ZIP](https://github.com/NullMagic2/Impress/releases/tag/v0.8.7-38) |
| Linux Mint 22.x | [Mint package](https://github.com/NullMagic2/Impress/releases/tag/v0.8.7-38-mint22) |
| Ubuntu 26.04 LTS | [Ubuntu package](https://github.com/NullMagic2/Impress/releases/tag/v0.8.7-38-ubuntu) |
| Ubuntu 24.04 LTS | [Ubuntu package](https://github.com/NullMagic2/Impress/releases/tag/v0.8.7-38-ubuntu) |
| Debian 13 | [Debian package](https://github.com/NullMagic2/Impress/releases/tag/v0.8.7-38-debian13) |

Each download includes the desktop editor and command-line converter. Extract the Windows ZIP and run `Impress.exe`. For Linux, see [package installation and validation](docs/LINUX-PACKAGES.md).

The [source archive](https://github.com/NullMagic2/Impress/releases/tag/v0.8.7-38) and the repository contain the same release source.

Open Impress to start with an empty document, or use **File → Open** to work on an existing file. Save in `.impress` to keep the native document, or choose another supported format with **Save as**.

## Manage fonts

On **Home**, open the font family dropdown and choose **Manage fonts…**. Type your own sample to compare styles, kerning and ligatures. Use **Add fonts…** to import OTF or TTF files for Impress. Hiding a family keeps it available to existing documents. Removing a local family deletes only the copies that Impress made.

![Font Manager showing Times New Roman (Gyre) and its four available styles](docs/images/font-manager.png)

## Design a chart

Open **Insert → Chart**, choose a chart type, then edit or paste your values in **Data**. In **Design**, pick a palette or open the color menu for a single series or pie slice. **Reset colors** restores the palette. Select an inserted chart and choose **Edit chart** to make further changes.

![Chart wizard showing the E-book color menu and a live preview of monthly book sales](docs/images/chart-wizard.png)

## Learn more

- [Links and the clipboard](docs/LINKS-AND-CLIPBOARD.md)
- [Equations](docs/EQUATIONS.md) and [typography](docs/TYPOGRAPHY.md)
- [Styles](docs/STYLE-UPDATE.md) and [spellchecking](docs/SPELLCHECKING.md)
- [Page rulers](docs/PAGE-RULERS.md), [tab stops](docs/TAB-STOPS.md), and [recent files and table snapping](docs/RECENT-FILES-AND-TABLE-SNAP.md)
- [Building from source](docs/BUILDING.md), [architecture](ARCHITECTURE.md), and [contribution style](STYLE_GUIDE.md)
- [Project history](HISTORY.md)

## License and credits

Impress is distributed under the [MIT License](LICENSE). The interface uses [Yaru artwork](crates/gui/assets/ribbon/YARU_ICONS.md), and bundled third-party components retain their own licenses.
