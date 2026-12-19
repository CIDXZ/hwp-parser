# hwp-parser

A lightweight converter for Hangul Word Processor (한글) documents, `.hwp`
and `.hwpx`, to HTML, Markdown or plain text. The whole thing is a 170 KB
(gzipped) WebAssembly module: small enough to send to a browser, and fast
enough to run inside a free Cloudflare Worker.

한글 문서(.hwp, .hwpx)를 HTML, 마크다운, 텍스트로 변환하는 가벼운
라이브러리입니다. 170 KB(gzip) 크기라 브라우저나 Cloudflare Workers 무료
플랜에서도 바로 쓸 수 있습니다.

```js
import { hwpToHtml, hwpToMarkdown, hwpToText } from 'hwp-parser';
import { readFileSync } from 'node:fs';

const file = readFileSync('report.hwp');   // or .hwpx
const html = hwpToHtml(file);      // standalone page, formatting intact
const md   = hwpToMarkdown(file);  // headings, lists, tables, links, footnotes
const text = hwpToText(file);      // plain text for search and embeddings
```

## Why it exists

We needed HWP documents on a website without making visitors download a
whole office suite. The existing WebAssembly option, rhwp, is a full viewer
and editor: 29 MB of WASM (11 MB gzipped), plus a text measuring callback
from the host. That is fine for a desktop style editor, but too heavy to ship
to every visitor, and too slow to run per request on an edge function.

hwp-parser does one job: take the file and give back its content. No layout
engine, no fonts, no canvas, no dependencies at runtime. Just bytes in, a
string out.

|                                   | hwp-parser 0.3          | @rhwp/core 0.9.2          |
|-----------------------------------|-------------------------|---------------------------|
| What it is                        | Converter               | Full viewer and editor    |
| Output                            | HTML, Markdown, text    | SVG pages, page HTML      |
| WASM download                     | **390 KB (170 KB gzip)** | 29.2 MB (11.1 MB gzip)   |
| Start-up (load and instantiate)   | **6 ms**                | 120 ms                    |
| Time per document, median         | **5 ms** Markdown, 7 ms HTML | 273 ms page HTML     |
| Fits the free Workers 10 ms CPU budget | **17 of 18** documents (Markdown), 18 of 18 (text) | 0 of 18 |
| `.hwp` and `.hwpx`                | Yes                     | Yes                       |
| Editing, page layout, printing    | No                      | Yes                       |
| License                           | MPL-2.0                 | MIT                       |

Measured on 18 real Korean government and R&D forms (231 pages with
tables, pictures, footnotes and several sections each), warm, in Node 24.
Both libraries extract the same text: 99.4% of rhwp's characters appear in
our output and 99.98% of ours in rhwp's; the difference is mostly page
numbers, which rhwp draws on every page.

If you need page layout, editing or pixel accurate rendering, use rhwp. If
you need the document's content, small and fast, use this.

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
- A table inside a table cell becomes an inline HTML `<table>` in that cell,
  since Markdown has no syntax for it.
- Captions stay next to their table, picture or shape, on the side the document
  puts them.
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
  preview.srcdoc = hwpToHtml(bytes);   // <iframe id="preview" sandbox></iframe>
});
```

Text, font names and links from the document are escaped or filtered, and the
output never contains scripts. For files from people you don't trust, keep the
`sandbox` attribute on the iframe as a second layer.

Works with Vite, webpack 5 and other bundlers that understand
`new URL('…', import.meta.url)`.

The browser downloads the 170 KB module once and converts files locally, so
documents never leave the visitor's machine.

### Cloudflare Workers

```js
import { initSync, hwpToMarkdown } from 'hwp-parser/web';
import wasm from 'hwp-parser/web/hwp_parser_bg.wasm';

initSync({ module: wasm });   // once per isolate, not per request

export default {
  async fetch(request) {
    const bytes = new Uint8Array(await request.arrayBuffer());
    return new Response(hwpToMarkdown(bytes), {
      headers: { 'content-type': 'text/markdown; charset=utf-8' },
    });
  },
};
```

A complete Worker with `?format=md|txt|html` and error handling is in
[examples/cloudflare-worker](examples/cloudflare-worker). Its whole upload is
391 KiB (172 KiB gzipped).

The free plan gives each request 10 ms of CPU time. A typical document
converts in about 5 ms, and Markdown and text skip decoding pictures, so they
are the cheapest. Very large files go over: an HWPX with hundreds of KB of
compressed XML, or HTML output that embeds several MB of pictures, can take
15 to 75 ms. For those, use the paid plan (30 s by default) or convert in the
browser instead.

The web build is a plain ES module plus a `.wasm` file. It needs only
WebAssembly, `TextEncoder` and `TextDecoder`, so it should also run on other
edge runtimes. It is tested on Node and on Cloudflare's runtime (workerd).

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
// Skip decoding pictures when you only need the text:
let doc = hwp_parser::parse_with(&bytes, hwp_parser::ParseOptions { images: false })?;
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
  nested tables, captions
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
