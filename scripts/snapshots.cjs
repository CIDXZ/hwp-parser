#!/usr/bin/env node
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Golden snapshot tests for the HTML, text and Markdown renderers.
//
//   npm run build:node        build dist/node first
//   node scripts/snapshots.cjs           compare every sample against snapshots/
//   node scripts/snapshots.cjs --update  rewrite snapshots/ after an intended change

const { hwpToHtml, hwpToText, hwpToMarkdown } = require('../dist/node/hwp_parser.js');
const fs = require('fs');
const path = require('path');

const samplesDir = path.join(__dirname, '..', 'samples');
const snapshotsDir = path.join(__dirname, '..', 'snapshots');
const update = process.argv.includes('--update');

fs.mkdirSync(snapshotsDir, { recursive: true });
const files = fs.readdirSync(samplesDir).filter((f) => /\.hwpx?$/.test(f)).sort();

const formats = [
  ['html', (b) => hwpToHtml(b), (o) => o.includes('<html') && o.length >= 100],
  ['txt', (b) => hwpToText(b), (o) => typeof o === 'string'],
  ['md', (b) => hwpToMarkdown(b), (o) => typeof o === 'string'],
];

let failed = 0;
let checked = 0;
for (const f of files) {
  const bytes = new Uint8Array(fs.readFileSync(path.join(samplesDir, f)));
  for (const [ext, convert, looksOk] of formats) {
    checked++;
    // foo.hwp -> foo.md, foo.hwpx -> foo.hwpx.md (so a .hwp and .hwpx pair never collide)
    const snap = path.join(snapshotsDir, f.endsWith('.hwpx') ? `${f}.${ext}` : f.replace(/\.hwp$/, '.' + ext));
    const label = `${f} (${ext})`;
    let out;
    try {
      out = convert(bytes);
    } catch (e) {
      console.error(`  ERROR    ${label}: ${e.message || e}`);
      failed++;
      continue;
    }
    if (!looksOk(out)) {
      console.error(`  BAD      ${label}: unexpected output (${out.length} bytes)`);
      failed++;
      continue;
    }
    if (update) {
      fs.writeFileSync(snap, out);
      console.log(`  WROTE    ${label} (${out.length} bytes)`);
    } else if (!fs.existsSync(snap)) {
      console.error(`  MISSING  ${label}: no snapshot, run with --update`);
      failed++;
    } else if (fs.readFileSync(snap, 'utf8') !== out) {
      console.error(`  CHANGED  ${label}`);
      failed++;
    } else {
      console.log(`  MATCH    ${label}`);
    }
  }
}

console.log(`\n${checked - failed}/${checked} ok`);
if (failed && !update) {
  console.error('If the change is intended: node scripts/snapshots.cjs --update, then commit snapshots/');
}
process.exit(failed ? 1 : 0);
