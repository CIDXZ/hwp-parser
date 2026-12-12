#!/usr/bin/env node
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Golden snapshot tests for the HTML renderer.
//
//   npm run build:node        build dist/node first
//   node scripts/snapshots.cjs           compare every sample against snapshots/
//   node scripts/snapshots.cjs --update  rewrite snapshots/ after an intended change

const { hwpToHtml } = require('../dist/node/hwp_parser.js');
const fs = require('fs');
const path = require('path');

const samplesDir = path.join(__dirname, '..', 'samples');
const snapshotsDir = path.join(__dirname, '..', 'snapshots');
const update = process.argv.includes('--update');

fs.mkdirSync(snapshotsDir, { recursive: true });
const files = fs.readdirSync(samplesDir).filter((f) => f.endsWith('.hwp')).sort();

let failed = 0;
for (const f of files) {
  const snap = path.join(snapshotsDir, f.replace(/\.hwp$/, '.html'));
  let html;
  try {
    html = hwpToHtml(new Uint8Array(fs.readFileSync(path.join(samplesDir, f))));
  } catch (e) {
    console.error(`  ERROR    ${f}: ${e.message || e}`);
    failed++;
    continue;
  }
  if (!html.includes('<html') || html.length < 100) {
    console.error(`  BAD      ${f}: output does not look like HTML (${html.length} bytes)`);
    failed++;
    continue;
  }
  if (update) {
    fs.writeFileSync(snap, html);
    console.log(`  WROTE    ${f} (${html.length} bytes)`);
  } else if (!fs.existsSync(snap)) {
    console.error(`  MISSING  ${f}: no snapshot, run with --update`);
    failed++;
  } else if (fs.readFileSync(snap, 'utf8') !== html) {
    console.error(`  CHANGED  ${f}`);
    failed++;
  } else {
    console.log(`  MATCH    ${f}`);
  }
}

console.log(`\n${files.length - failed}/${files.length} ok`);
if (failed && !update) {
  console.error('If the change is intended: node scripts/snapshots.cjs --update, then commit snapshots/');
}
process.exit(failed ? 1 : 0);
