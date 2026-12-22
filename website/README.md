# Xenon website

Landing page for Xenon: Vite, React 19, TypeScript and Tailwind CSS v4. The build renders the page to
plain HTML and CSS (`scripts/prerender.js`), so visitors download no JavaScript.

```bash
npm install
npm run dev      # local preview
npm run build    # static output in dist/
```

Every number, link and file size the page shows is in `src/site.ts`. The performance figures are
the measured ones from `docs/PERFORMANCE.md`; update both together.

Hosted on Cloudflare Pages: https://xenonbrowser.pages.dev (project `xenonbrowser`). Pushing a change in
`website/` to `main` builds and publishes it.
