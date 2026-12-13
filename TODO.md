# HWP Parser TODO

## Completed
- HWPX (.hwpx / OWPML) input, mapped onto the same model (0.3.0)
- Markdown and plain text output (0.2.0)
- OLE compound file parsing, zlib decompression
- FileHeader (signature, version, flags)
- Record parsing (TagID:10 + Level:10 + Size:12, extended size)
- DocInfo: FaceName (multi-lang via ID_MAPPINGS), CharShape, ParaShape, BorderFill, BinData, Numbering, Bullets
- Text: UTF-16LE decoding, inline control chars, char shape runs, tab/linebreak/hyphen
- Formatting: bold, italic, underline, strikeout, super/subscript, text color, underline/strikeout colors, letter spacing, font size, multi-language font fallback (KR+EN)
- Paragraphs: alignment (6 types), margins, indent (hanging indent clamp), spacing, line spacing (4 types), numbering (14 format types), bullets, counter state tracking
- Tables: full cell matrix, row/col spans, per-cell borders/fills, margins (0xFFFF sentinel), vertical alignment, nested content, column width distribution, cell-width margin clamping
- Borders/Fills: 18 line types, 16 widths (px), per-side colors, solid fills, gradients (linear/radial/conic/square with color stops), image fills (tile/stretch/center)
- Controls: tbl, gso ($pic/textbox/eqed/drawings), secd, head, foot, fn, en, cold, atno, tdut, %hlk
- Page layout: page size, margins, orientation, headers/footers, footnotes/endnotes, columns (CSS), page breaks
- Images: BinData extraction, zlib decompression, base64 embedding, MIME detection
- Spec errata: LIST_HEADER 8 bytes, BorderFill per-side structs, border type 0=none, numbering header 12 bytes, CharShape 5.1 strikeout validation

- Tab stops: TabDef parsing (props, tab items with position/type/fill), ParaShape.tab_def_id, rendered as `<span class="htab">`
- Paragraph border/background: ParaShape.border_fill_id + border_spacing, rendered as CSS borders/background-color on `<p>` classes
- CharShape width ratios (장평): UINT8[7] at offset 14-20, rendered as CSS `font-stretch`
- CharShape emphasis dots: bit 22 in attrs, rendered as CSS `text-emphasis: dot`
- Cell-width margin clamping: paragraphs inside table cells have margins scaled proportionally when total exceeds 75% of cell width

- Table "Row Size" (TABLE offset 18) turned out to be cells per row, not heights; no longer rendered (0.3.0)
- Style definitions: HWPTAG_STYLE parsed (name, en_name, type, next_style_id, para_shape_id, char_shape_id) — not used for rendering since paragraphs reference shapes directly
- Page number position (`pgnp`): parsed and ignored, since continuous HTML has no pages (0.1.1 fixed a stray "#" it used to insert)
- Vector drawing rendering: line/rect/ellipse/arc/polygon/curve returned as Drawing items, rendered as inline SVG with basic shape outlines

---

## Medium Impact (some documents use these, not yet implemented)

### OLE objects (HWPTAG_SHAPE_COMPONENT_OLE)
- Embedded Excel spreadsheets, Word documents, etc.
- Complex — requires OLE-within-OLE parsing

### Charts (HWPTAG_CHART_DATA, tag 0x050, Tables 144-147)
- Embedded chart objects (bar, line, pie, etc.)
- Would need charting library or SVG generation

### Form controls (HWPTAG_FORM_OBJECT, tag 0x04C)
- Checkboxes, text fields, radio buttons, combo boxes
- Need: parse form object type and properties, render as HTML form elements

---

## Low Impact (rare in practice)

### Track changes (HWPTAG_TRACK_CHANGE, tag 0x051)
- Revision marks (insertions, deletions, formatting changes)
- HWPTAG_TRACK_CHANGE_AUTHOR for author/date metadata

### Memos/comments (HWPTAG_MEMO_SHAPE/LIST, tags 0x04D-0x04E)
- Document annotations/sticky notes

### Video (HWPTAG_VIDEO_DATA, tag 0x053, Table 148)
- Embedded video media

### TextArt (HWPTAG_SHAPE_COMPONENT_TEXTART, tag 0x04B)
- Decorative shaped text (WordArt equivalent)

### Document metadata (HWPTAG_DOC_DATA)
- Author, creation date, word/char/paragraph counts

### Encrypted documents
- FileHeader flag bit 1 = encrypted
- Requires password-based decryption of streams

### CharShape character positions (offset 35-41)
- INT8[7] per-language vertical position offset, -100% to +100%
- Rarely used outside of specialized typesetting

### CharShape shadow (offset 50-51)
- Shadow spacing X/Y
- Rarely visible in practice

### HWPTAG_PARA_LINE_SEG (tag 0x035, Table 52)
- Line breaking information — informational, not needed for rendering

### HWPTAG_PARA_RANGE_TAG (tag 0x036, Table 53)
- Paragraph range markers — informational

### HWPTAG_FOOTNOTE_SHAPE (tag 0x03A, Table 136)
- Footnote separator line style, spacing properties
- Currently using default footnote styling

---

## Phase 5: WASM Build + npm Package
- `wasm-pack build` targeting web
- npm package: `hwp-to-html(bytes) -> string`
- TypeScript type definitions
- Bundle size optimization
