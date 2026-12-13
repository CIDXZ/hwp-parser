# Changelog

## 0.2.0

New:

- `hwpToMarkdown` / `hwp_to_markdown`: GitHub flavoured Markdown with
  headings, lists, tables, links, bold / italic / strikethrough and
  footnotes. Pictures are placeholders unless `embedImages` is set.
- `hwpToText` / `hwp_to_text`: plain text for search and embeddings.
- `parse` (Rust): parse once, get the document model.
- CLI: `--format html|md|txt`, format from the output extension,
  `--embed-images`, and output to stdout when no output file is given.

Fixed:

- A stray `#` appeared where Hancom stores the page number position
  (`pgnp`), often at the start of the first paragraph.
- Tabs left two junk characters behind them. A tab is an 8 WCHAR inline
  control, not a 1 WCHAR character.
- Bold, italic and other character styles could start a few characters off
  in paragraphs that begin with controls. Style offsets are raw WCHAR
  offsets and are now mapped to character positions.
- Controls after a hyperlink could be placed at the wrong position.
- Hyperlinks now end where their field ends instead of running to the end
  of the paragraph.
- Characters outside the Basic Multilingual Plane (UTF-16 surrogate pairs)
  were dropped. Hancom's private-use corner brackets are mapped to 「 」.

## 0.1.0

- First release: HWP 5.0 to HTML in Rust and WebAssembly.
