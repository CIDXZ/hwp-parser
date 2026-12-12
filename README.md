# hwp-parser

Convert HWP 5.0 documents (Hangul Word Processor, 한글) to HTML. Written in
Rust, compiled to a 230 KB WebAssembly module, runs in Node and the browser.

한글(HWP 5.0) 문서를 HTML로 변환하는 가벼운 Rust/WebAssembly 라이브러리입니다.

```js
import { hwpToHtml } from 'hwp-parser';
import { readFileSync } from 'node:fs';

const html = hwpToHtml(readFileSync('report.hwp'));
```

## Why this one

Most HWP libraries are either full document viewers or unmaintained. This
one does a single job: take an `.hwp` file and give back clean HTML with the
formatting intact. That makes it a good fit for servers, search indexing,
feeding documents to an LLM, email previews, or anywhere you want the content
of a Korean government form without shipping an office suite.

|                    | hwp-parser       | @rhwp/core 0.9.2          | hwp.js        |
|--------------------|------------------|---------------------------|---------------|
| What it is         | HWP to HTML      | Full viewer and editor    | Viewer        |
| WASM size          | 231 KB           | 29 MB                     | (pure JS)     |
| HWPX               | Not yet          | Yes                       | No            |
| Last npm release   | 2026             | Dec 2026                  | 2020          |
| License            | MPL-2.0          | MIT                       | Apache-2.0    |

If you need page layout, editing or pixel accurate rendering, use rhwp. If you
need the document as HTML, fast and small, use this.

Speed: the bundled test documents convert in under a millisecond each. A set
of 18 real Korean government and R&D forms (tables, images, footnotes,
multi-section) converts in about 160 ms total in Node.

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

`hwpToHtml` throws if the file is not a valid HWP 5.0 document or is
password protected.

### Browser

```js
import init, { hwpToHtml } from 'hwp-parser/web';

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
hwp-parser = "0.1"
```

```rust
let bytes = std::fs::read("input.hwp")?;
let html = hwp_parser::hwp_to_html(&bytes)?;
```

### Command line

```sh
cargo install hwp-parser
hwp2html input.hwp output.html
```

## What it handles

- **Text:** fonts per language (Korean and Latin fallback), size, bold,
  italic, underline, strikeout, super and subscript, colours, letter spacing,
  character width (장평), emphasis dots
- **Paragraphs:** six alignment modes, margins, hanging indents, line spacing,
  tab stops, borders and backgrounds, 14 numbering formats, bullets
- **Tables:** merged cells, per-cell borders and fills, row heights,
  vertical alignment, nested tables
- **Borders and fills:** 18 line styles, gradients (linear, radial, conic,
  square), image fills
- **Objects:** pictures (embedded as base64), text boxes, equations (as
  script), lines, rectangles, ellipses, arcs, polygons and curves as SVG
- **Layout:** page size and margins, headers and footers, footnotes and
  endnotes, columns, page breaks, hyperlinks, 덧말

Not supported yet: HWPX (`.hwpx`), password protected files, charts, OLE
objects, form controls, track changes and memos. See [TODO.md](TODO.md).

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

본 제품은 한글과컴퓨터의 한/글 문서 파일(.hwp) 공개 문서를 참고하여
개발하였습니다. "HWP" and "한글" are trademarks of Hancom Inc. This project
is not affiliated with Hancom.
