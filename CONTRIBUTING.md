# Contributing

Bug reports are the most useful thing you can send. If a document renders
wrong, open an issue with a screenshot of how it looks in Hancom Office and
how it looks after conversion. If you can share the file, attach it. If you
can't (most real documents are private), describe the feature that breaks:
a merged table cell, a footnote, a gradient fill.

## Building

You need Rust (stable), [wasm-pack](https://rustwasm.github.io/wasm-pack/)
and Node 18+.

```sh
cargo build --release      # native library and the hwp2html CLI
npm run build              # WASM builds in dist/node and dist/web
npm test                   # snapshot tests against samples/
```

If you change the HTML output on purpose, refresh the snapshots and commit
them with your change:

```sh
node scripts/snapshots.cjs --update
```

## Pull requests

- Keep one change per pull request.
- Spec deviations you discover go in `HWP_SPEC_ERRATA.md`, with the table
  number from the official spec.
- New samples must be documents you created or that are licensed for
  redistribution. See `samples/NOTICE.md`.

By contributing you agree your contribution is licensed under MPL-2.0, the
same as the rest of the project.
