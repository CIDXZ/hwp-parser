# Changelog

## 0.3.3

Fixed:

- HWPX: ordinary text was often marked as struck through, in HTML and Markdown.
  Hancom writes `strikeout shape="3D"` for text that has no strikethrough. Real
  strikethrough is still kept.
- Captions of tables were dropped in both formats, including the
  "(단위: 천명, %)" lines that give a table its units. HWPX also dropped the
  captions of pictures and shapes. They now appear before or after their object,
  on the side the document puts them. In HTML, the caption of a floating object
  no longer covers it.
- Markdown: a table inside a table cell keeps its rows and columns, as an inline
  HTML `<table>`. It used to be flattened into lines of text.
- HWP: a group with several text boxes kept only the last one.
- Markdown: a `|` in an equation inside a table no longer splits the cell.

## 0.3.2

Security. Update if you show converted documents from people you don't trust:

- A crafted font name could close the `<style>` element in the HTML output and
  add its own markup, scripts included. Font names are now escaped.
- Links with a scheme other than `http`, `https`, `mailto`, `tel` or `ftp`
  (`javascript:`, `data:`, `file:`) are no longer written to HTML or Markdown.
  Their text is kept. Links without a scheme still work.
- A line break in an equation could end its code span in Markdown and let the
  rest through as raw HTML.

All earlier versions are affected. Output for ordinary documents is unchanged.

## 0.3.1

New:

- Cloudflare Workers example (`examples/cloudflare-worker`), tested on
  workerd. The whole Worker is 391 KiB (172 KiB gzipped).
- Rust: `parse_with(data, ParseOptions { images: false })` parses without
  decoding pictures.

Faster:

- Text and Markdown no longer decode pictures they never use (unless
  `embedImages` is set). On a 3 MB document with large pictures, Markdown
  went from about 300 ms to 40 ms.
- HWPX parsing is about twice as fast: the XML tree borrows from the source,
  attributes are read on demand, Hancom's cached line layout is skipped, and
  ZIP entries inflate in one pass.
- Decompression uses the zlib-rs backend, 25 to 30% faster than miniz_oxide
  in WebAssembly, for 16 KB more gzipped.

Fixed:

- HTML now maps symbol font characters (Wingdings arrows, check marks) to
  standard Unicode, as Markdown and text already did. They showed as empty
  boxes without the font.

## 0.3.0

New:

- HWPX (`.hwpx`, OWPML) support in every function: `hwpToHtml`,
  `hwpToMarkdown`, `hwpToText`, `parse` and the CLI. The format is detected
  from the file's first bytes, so mislabelled files work too. HWPX is mapped
  onto the same document model as HWP, so the same document saved in both
  formats converts to the same output.
- Four HWPX sample documents and their snapshots.

Fixed (HWP 5.0):

- Table cells lost their vertical alignment. The LIST_HEADER properties word
  is at offset 4, not 2.
- Equations were never extracted. They are `eqed` controls, not `gso `.
- Pictures stopped at the first BinData stream with an extension outside a
  fixed list (WMF, for example), so later pictures came out empty. BinData
  streams are now listed instead of guessed.
- Numbered and bulleted paragraphs used the wrong numbering or bullet
  definition (ids are 1-based). Checkbox bullets now show as ☐ instead of a
  plain dash in HTML.
- Table rows got a meaningless `min-height` from the TABLE record's Row Size
  values, which are cell counts.
- Markdown and text footnotes no longer repeat the note number at the start
  of the note text.
- Trailing whitespace is trimmed from equation scripts.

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
