# Browser test harness (Linux)

* `run.sh` launches Xenon under Xvfb with DevTools.
* `raw.js <url-part> <js>` evaluates JS in a page without changing browser-wide settings.
* `drive.js` drives the UI page with Playwright.
* `pss.py <pattern>` sums the memory (PSS) of matching processes.
* `site/` contains test pages: Shields (`index.html` with ad script, pixel and ad-styled elements), a login form and a popup/download page. Serve them with `python3 -m http.server 8000`, plus a second server on port 8001 for the "ad" resources.
