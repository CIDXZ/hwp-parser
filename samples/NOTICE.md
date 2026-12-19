# Sample files

The `.hwp` files in this folder are small feature test documents taken from
[hahnlee/hwp-rs](https://github.com/hahnlee/hwp-rs)
(`crates/hwp/tests/integration/project/files/`), licensed under the
Apache License 2.0. Copyright belongs to their original authors. They are
included unmodified, only as test input.

The `.hwpx` files (`footnote-page-tail.hwpx`, `outline_navigation_panel_demo.hwpx`,
`test-image.hwpx`, `yeongwol-hancom-2020.hwpx`) are test documents taken from
[edwardkim/rhwp](https://github.com/edwardkim/rhwp), included unmodified, only
as test input, under its MIT License:

> MIT License
>
> Copyright (c) 2025-2026 Edward Kim
>
> Permission is hereby granted, free of charge, to any person obtaining a copy
> of this software and associated documentation files (the "Software"), to deal
> in the Software without restriction, including without limitation the rights
> to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
> copies of the Software, and to permit persons to whom the Software is
> furnished to do so, subject to the following conditions:
>
> The above copyright notice and this permission notice shall be included in all
> copies or substantial portions of the Software.
>
> THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
> IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
> FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
> AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
> LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
> OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
> SOFTWARE.

`untrusted-strings.hwpx` is `outline_navigation_panel_demo.hwpx` from the same
source, modified: its font names, numbering, text, links and an equation try to
add markup to the output. The snapshots prove that they can't.

`captions-nested-table.hwpx` is built on the same file, with a new body: captions
on tables and shapes, a table inside a table, and text with and without real
strikethrough.

The parser itself is licensed under MPL-2.0 (see `../LICENSE`).

If you want to contribute a sample, it must be a document you made yourself,
or one whose license allows redistribution. Never add real letters, forms or
anything with personal data in it.
