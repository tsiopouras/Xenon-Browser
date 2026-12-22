// Turn dist/ into a static page: the rendered markup goes into index.html and no JavaScript is shipped.
import { readFileSync, rmSync, readdirSync, writeFileSync } from 'node:fs'
import { html } from '../node_modules/.ssr/prerender.js'

const page = readFileSync('dist/index.html', 'utf8')
  .replace(/\s*<script type="module".*?<\/script>/s, '')
  .replace('<div id="root"></div>', () => `<div id="root">${html}</div>`)
if (page.includes('<script') || !page.includes(html)) throw new Error('prerender failed')
writeFileSync('dist/index.html', page)
for (const f of readdirSync('dist/assets')) if (f.endsWith('.js')) rmSync(`dist/assets/${f}`)
