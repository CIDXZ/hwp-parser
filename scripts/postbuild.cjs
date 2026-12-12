// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// wasm-pack drops a catch-all .gitignore into each output dir, which would
// hide the build from npm. Remove it, and mark the web build as ESM.
const fs = require('fs');
const path = require('path');
const dist = path.join(__dirname, '..', 'dist');
for (const target of ['node', 'web']) {
  fs.rmSync(path.join(dist, target, '.gitignore'), { force: true });
}
if (fs.existsSync(path.join(dist, 'web'))) {
  fs.writeFileSync(path.join(dist, 'web', 'package.json'), '{ "type": "module" }\n');
}
