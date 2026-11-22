#!/usr/bin/env node
// Writes web/public/THIRD-PARTY-LICENSES.txt (THIRD-PARTY-LICENSES in the repository root is a
// link to it): the Rust crates in the binary (cargo-about, about.toml + about.hbs) and the
// frontend's production dependencies with the licence text each package ships
// (pnpm licenses list --prod), fonts included. Being in web/public, the file is part of every
// frontend build (web/dist/THIRD-PARTY-LICENSES.txt).
//
// Run from the repository root after `pnpm -C web install --frozen-lockfile`:
//     node scripts/third-party-licenses.mjs
// Needs cargo-about 0.9 (`cargo install --locked --features cli cargo-about`) and pnpm.

import { execFileSync } from 'node:child_process'
import { readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const run = (cmd, args) =>
  execFileSync(cmd, args, { cwd: root, encoding: 'utf8', maxBuffer: 256 << 20, stdio: ['ignore', 'pipe', 'inherit'] })

const rust = run('cargo', ['about', 'generate', '--locked', 'about.hbs']).trimEnd()

// {"MIT": [{name, versions, paths, license, author, homepage}, …], …}
const byLicense = JSON.parse(run('pnpm', ['-C', 'web', 'licenses', 'list', '--prod', '--json']))

// Used only for a package that declares MIT but ships no licence file.
const MIT = (holder) => `MIT License

Copyright (c) ${holder}

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.`

const licenceFile = /^(licen[sc]e|copying|notice)/i

// one block per distinct text, so the many packages sharing a licence file appear together
const blocks = new Map()
const overview = []
for (const license of Object.keys(byLicense).sort()) {
  let count = 0
  for (const pkg of byLicense[license]) {
    pkg.paths.forEach((dir, i) => {
      count += 1
      const label = `${pkg.name} ${pkg.versions[i] ?? pkg.versions[0]}`
      const files = readdirSync(dir).filter((f) => licenceFile.test(f)).sort()
      let text
      if (files.length > 0) {
        text = files.map((f) => readFileSync(join(dir, f), 'utf8').replace(/\r\n/g, '\n').trim()).join('\n\n')
      } else if (license === 'MIT') {
        text =
          '(The package declares "MIT" in its package.json and ships no licence file; standard text:)\n\n' +
          MIT(pkg.author || `the ${pkg.name} authors`)
      } else {
        throw new Error(`${label}: licence ${license} but no licence file in the package`)
      }
      const key = `${license}\n${text}`
      if (!blocks.has(key)) blocks.set(key, { license, text, used: [] })
      blocks.get(key).used.push(`  - ${label}${pkg.homepage ? `: ${pkg.homepage}` : ''}`)
    })
  }
  overview.push(`  - ${license}: ${count}`)
}

const rule = '-'.repeat(80)
const web = [...blocks.values()]
  .map((b) => `${rule}\n${b.license}\n\nUsed by:\n${b.used.sort().join('\n')}\n\n${b.text}\n`)
  .join('\n')

const out = `THIRD-PARTY LICENSES: kutup-home (kutup-home-dashboard)
=======================================================

kutup-home itself is licensed under AGPL-3.0-only (see LICENSE). The released binary and the
built frontend also contain the third-party software listed below, each under its own
licence. This file is generated; do not edit it by hand. To regenerate it after a dependency
change (needs cargo-about 0.9 and pnpm, with web/node_modules installed):

    node scripts/third-party-licenses.mjs

The file lives in web/public, so every frontend build contains it
(web/dist/THIRD-PARTY-LICENSES.txt, served as /THIRD-PARTY-LICENSES.txt).

${rust}


PART 2: FRONTEND (production dependencies bundled into web/dist)
================================================================

Includes the IBM Plex fonts (@fontsource packages, SIL Open Font License 1.1), whose font
files are copied to web/dist/assets.

Overview
--------

${overview.join('\n')}

Licence texts
-------------

${web}`

const target = 'web/public/THIRD-PARTY-LICENSES.txt'
writeFileSync(join(root, target), out.replace(/[ \t]+$/gm, '').trimEnd() + '\n')
console.error(`wrote ${target} (${blocks.size} frontend licence texts)`)
