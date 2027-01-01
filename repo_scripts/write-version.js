/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
const fs = require('node:fs');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const root = path.resolve(__dirname,'..');
const version = execFileSync('git',['describe','--tags','--always','--dirty'],{cwd:root,encoding:'utf8'}).trim();
if (!version || !/^[A-Za-z0-9._+\/-]+$/.test(version)) throw new Error('Invalid git-derived version');
fs.writeFileSync(path.join(root,'.version'),version+'\n');
console.log('Build revision:',version);
