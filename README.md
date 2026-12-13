# hwp-parser

Convert Hangul Word Processor (한글) documents, both `.hwp` (HWP 5.0) and
`.hwpx` (OWPML), to HTML, Markdown or plain text. Written in Rust, compiled to
a 370 KB WebAssembly module (150 KB gzipped), runs in Node and the browser.

한글 문서(.hwp, .hwpx)를 HTML, 마크다운, 텍스트로 변환하는 가벼운
Rust/WebAssembly 라이브러리입니다.

```js
import { hwpToHtml, hwpToMarkdown, hwpToText } from 'hwp-parser';
import { readFileSync } from 'node:fs';

const file = readFileSync('report.hwp');
const html = hwpToHtml(file);      // standalone page, formatting intact
const md   = hwpToMarkdown(file);  // headings, lists, tables, links, footnotes
const text = hwpToText(file);      // plain text for search and embeddings
```

## Why this one

Most HWP libraries are either full document viewers or unmaintained. This
one does a single job: take an `.hwp` or `.hwpx` file and give back its content, as
clean HTML with the formatting intact, as Markdown, or as plain text. That
makes it a good fit for servers, search indexing, RAG pipelines and LLMs,
email previews, or anywhere you want the content of a Korean government form
without shipping an office suite.

|                    | hwp-parser       | @rhwp/core 0.9.2          | hwp.js        |
|--------------------|------------------|---------------------------|---------------|
| What it is         | HWP converter    | Full viewer and editor    | Viewer        |
| Output             | HTML, Markdown, text | SVG pages, page HTML  | Canvas        |
| WASM size          | 370 KB           | 29 MB                     | (pure JS)     |
| HWPX               | Yes              | Yes                       | No            |
| Last npm release   | 2026             | Dec 2026                  | 2020          |
| License            | MPL-2.0          | MIT                       | Apache-2.0    |

If you need page layout, editing or pixel accurate rendering, use rhwp. If you
need the document's content as HTML, Markdown or text, fast and small, use
this.

Speed: the bundled test documents convert in under a millisecond each. A set
of 18 real Korean government and R&D forms (231 pages with tables, images,
footnotes and multiple sections) converts in about 0.3 s to HTML and 0.2 s to
Markdown or text, in total, in Node. On 12 HWPX files, HTML conversion took
0.46 s in total against 4.5 s for rhwp's page HTML, with 99.3 to 100% of the
same characters in the output.

### HWP and HWPX

The format is detected from the file's first bytes, not its extension, so a
`.hwpx` that is really an HWP 5.0 file (which happens) still works. Both
formats go through the same document model and renderers: the same document
saved as `.hwp` and as `.hwpx` gives the same HTML, Markdown and text.

## Install

```sh
npm install hwp-parser
```

### Node

```js
import { hwpToHtml } from 'hwp-parser';     // or require('hwp-parser')
import { readFileSync, writeFileSync } from 'node:fs';

const html = hwpToHtml(readFileSync('input.hwp'));
writeFileSync('output.html', html);
```

| Function | Returns |
|---|---|
| `hwpToHtml(bytes)` | A standalone HTML page with styles, tables, pictures (as base64) and footnotes |
| `hwpToMarkdown(bytes, embedImages?)` | GitHub flavoured Markdown. Pictures become `![image]()` placeholders unless `embedImages` is `true` |
| `hwpToText(bytes)` | Plain text: one line per paragraph, table rows as tab separated lines |

All three accept `.hwp` and `.hwpx` bytes, and throw if the file is neither
or is password protected.

### Markdown and text output

Made for search indexes, embeddings and LLM prompts:

- Outline paragraphs become `#` headings, bullets become `-` lists, and the
  document's own numbering (`1.`, `가.`, `①`) is kept as written.
- Bold, italic, strikethrough and hyperlinks are kept in Markdown.
- Data tables become Markdown tables (tab separated rows in text). Merged
  cells keep their content in the first cell, and fully empty spacer
  rows and columns are dropped. One-row and one-column tables, which Korean
  forms use as boxes and banners, become ordinary paragraphs.
- Footnotes and endnotes appear as `[^1]` references with their text at the
  end of the section (`[1]` in text).
- Headers and footers are left out, since they repeat on every page.
- Symbol font characters (Wingdings arrows, check marks) are mapped to
  standard Unicode so they don't vanish.

### Browser

```js
import init, { hwpToHtml, hwpToMarkdown, hwpToText } from 'hwp-parser/web';

await init();   // loads hwp_parser_bg.wasm once

input.addEventListener('change', async () => {
  const bytes = new Uint8Array(await input.files[0].arrayBuffer());
  preview.srcdoc = hwpToHtml(bytes);
});
```

Works with Vite, webpack 5 and other bundlers that understand
`new URL('…', import.meta.url)`.

### Rust

```toml
[dependencies]
hwp-parser = "0.3"
```

```rust
let bytes = std::fs::read("input.hwp")?;
let html = hwp_parser::hwp_to_html(&bytes)?;
let md = hwp_parser::hwp_to_markdown(&bytes, Default::default())?;
let text = hwp_parser::hwp_to_text(&bytes)?;

// Or parse once and walk the document model yourself:
let doc = hwp_parser::parse(&bytes)?;
```

### Command line

```sh
cargo install hwp-parser
hwp2html input.hwp output.html      # format from the extension
hwp2html input.hwp notes.md         # Markdown
hwp2html input.hwp --format txt     # plain text to stdout
hwp2html form.hwpx form.md          # .hwpx works the same way
hwp2html input.hwp out.md --embed-images
```

## What it handles

- **Text:** fonts per language (Korean and Latin fallback), size, bold,
  italic, underline, strikeout, super and subscript, colours, letter spacing,
  character width (장평), emphasis dots
- **Paragraphs:** six alignment modes, margins, hanging indents, line spacing,
  tab stops, borders and backgrounds, 14 numbering formats, bullets
- **Tables:** merged cells, per-cell borders and fills, vertical alignment,
  nested tables
- **Borders and fills:** 18 line styles, gradients (linear, radial, conic,
  square), image fills
- **Objects:** pictures (embedded as base64), text boxes, equations (as
  script), lines, rectangles, ellipses, arcs, polygons and curves as SVG
- **Layout:** page size and margins, headers and footers, footnotes and
  endnotes, columns, page breaks, hyperlinks, 덧말

Not supported yet: password protected files, charts, OLE objects, form
controls, track changes and memos. See [TODO.md](TODO.md).

## Spec errata

The official HWP 5.0 specification (revision 1.3) does not match what Hancom
Office actually writes in several places, including the BorderFill layout,
LIST_HEADER size and the numbering header. Every deviation this parser works
around is written up in [HWP_SPEC_ERRATA.md](HWP_SPEC_ERRATA.md), with the
table number and the real byte layout. If you are writing your own HWP
parser, start there.

## Contributing

Bug reports with a screenshot of the original and the converted output help
the most. See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

[MPL-2.0](LICENSE). You can use hwp-parser in any project, open or closed,
commercial or not. If you modify the parser's own files and distribute the
result, you have to publish those changes under MPL-2.0 too. The project name
is covered separately in [TRADEMARKS.md](TRADEMARKS.md).

본 제품은 한글과컴퓨터의 한/글 문서 파일(.hwp) 공개 문서와 개방형 워드프로세서
마크업 언어(OWPML) 문서를 참고하여 개발하였습니다. "HWP" and "한글" are trademarks of Hancom Inc. This project
is not affiliated with Hancom.
