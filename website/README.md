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

Hosted on Cloudflare Pages: https://getxenon.pages.dev (project `getxenon`).

To deploy, bundle `dist/` into one Pages `_worker.js` and upload it as a deployment. Either route works:
`wrangler pages deploy dist` with a normal Cloudflare login, or the commands below with an API token.

```bash
npm run build
python3 scripts/mkworker.py dist /tmp/_worker.js
curl -X POST "https://api.cloudflare.com/client/v4/accounts/$ACCOUNT_ID/pages/projects/getxenon/deployments" \
  -H "Authorization: Bearer $CLOUDFLARE_API_TOKEN" --form-string 'manifest={}' --form-string branch=main \
  -F "_worker.js=@/tmp/_worker.js;filename=_worker.js;type=application/javascript"
```
