# Privacy

## What Xenon sends, measured

Method: a fresh profile, Xenon left idle on its start page for 45 seconds, and every request Chromium
attempted recorded with Chromium's own network log (`--log-net-log`). No browsing happened, so everything
below is background traffic.

| | Hosts contacted while idle |
|---|---|
| Xenon 1.0.0 | `update.googleapis.com`, `dl.google.com`, `edgedl.me.gvt1.com` (component updater), `www.google.com` (search preconnect and "AI Mode" warm-up `/async/folae`), `clients2.google.com` (network time), `redirector.gvt1.com` (spellcheck dictionary), `easylist.to` and `malware-filter.gitlab.io` (list refresh on a fresh profile) |
| Xenon 1.1.0 | `redirector.gvt1.com` only. This is the hunspell spellcheck dictionary download, which happens on Linux; on Windows Chromium uses the Windows spellchecker instead (not yet verified on Windows) |

How 1.1.0 achieves this:

| Fix | How |
|---|---|
| No component updater, no background services | `--disable-component-update`, `--disable-background-networking`, unless *Download Chromium components from Google* is switched on |
| No hyperlink-auditing pings (`<a ping>`) | `--no-pings` |
| No reliability reports to Google | `--disable-domain-reliability` |
| No Google search warm-up, prefetch or preconnect | features `HttpDiskCachePrewarming`, `PreconnectToSearch`, `SearchPrefetchServicePrefetching` disabled, and Chromium's internal default search engine set to Xenon's engine |
| No network-time queries | feature `NetworkTimeServiceQuerying` disabled |
| No optimization hints, autofill server or media-router discovery | features `OptimizationHints`, `AutofillServerCommunication`, `MediaRouter` disabled |
| No DNS prefetching or preconnecting to sites you have not opened | `net.network_prediction_options = 2` |
| No list re-download right after install | the freshness check includes the bundled lists |
| Bookmarks do not contact each bookmarked site | the bookmarks bar and manager show letter icons instead of fetching `/favicon.ico` |
| Click-tracking parameters removed | `utm_*`, `fbclid`, `gclid`, `gbraid`, `wbraid`, `msclkid`, `dclid`, `yclid`, `twclid`, `ttclid`, `igshid`, `mc_cid`/`mc_eid`, `_hsenc`/`_hsmi`, `mkt_tok` and more are stripped from every navigation before the request is sent (even with Shields off). Tested: the server received `GET /login.html?id=5` for an address with `utm_source`, `fbclid` and `gclid`. |

### The trade-off: Chromium components

With component downloads off (the default), Chromium does not fetch:

* **Widevine.** DRM-protected video and music (Netflix, Spotify, Disney+ and similar) will not play.
* **CRLSet.** Google's list of revoked certificates; certificate validation itself still runs.

Switch on *Settings › Privacy › Download Chromium components from Google* (then restart) to get both back,
at the cost of regular contact with Google's update servers.

## Still contacted when you use features

* The sites you visit.
* Your search engine: when you search, and while typing if you switched on *Search suggestions* (off by default; never in private or Tor windows).
* `easylist.to`, `malware-filter.gitlab.io` and `raw.githubusercontent.com` (uBlock Origin lists, Brave's scriptlets) every 4 days, for filter-list updates.
* `xenon-download.pages.dev` (Xenon's download site, hosted by Cloudflare): once a day unless you switched off *Update automatically* (the welcome screens ask, and nothing is sent before that), or when you press *Check now*. It sees your IP address. No cookies are sent.
* Favicons of open tabs, from the site that declared them.
* `api.pwnedpasswords.com` (Have I Been Pwned), only when you press *Check for leaks*: the first 5 of 40 characters of each password's
  SHA-1 fingerprint, never a password, a user name or a site.
* `api.audius.co`, the Audius servers it sends songs from, and `i.ytimg.com` for pictures: only while the Music panel is used.
* The alias service you connected (DuckDuckGo, SimpleLogin or addy.io), when you make an address. SimpleLogin and addy.io are told the
  site it is for, as a note for you.
* `storage.googleapis.com` (Mozilla's storage for translation language packs), only when you press *Download* for a language
  pack. It learns which language pair you asked for and your IP address, not the page. No cookies are sent.
* `clients2.google.com` (and Google's download servers it redirects to), only when you install an extension from the Chrome Web Store.

## Tested against privacytests.org

`tests/privacy/run.mjs` runs Xenon on a GitHub computer against the real pages of [privacytests.org](https://privacytests.org),
with that site's own rules (2026-12-23, Linux; not an official result of that site):

| | Passed | Failed |
|---|---|---|
| As installed | 107 | 19 |
| Maximum privacy | 117 | 3 |

Failed with Maximum privacy: the IP address is hidden only in Tor windows (one check), and fonts you installed yourself can be
detected (two checks). As installed, sites can also keep cookies and storage until you delete them, see your time zone and the
site you came from, and images, styles, scripts and fonts of a site embedded in two others are shared while both are open.
Tracking cookies were judged by the blocked trackers and third-party cookies, not with that site's proxy.

## Protections and their limits

* **Fingerprinting protection** (on by default). Canvas, WebGL pixel and audio readouts get tiny noise that
  differs per site and per session, so those fingerprints cannot be matched across sites or restarts, and
  the processor, memory, screen, keyboard layout, graphics card and system version look the same for everyone. It does not
  hide installed fonts, language or browser version, and it does not cover workers. It is not Tor Browser, which makes everyone look the same;
  that matters most in Tor windows.
* **Cookie pop-ups** (hidden by default). EasyList's cookie list and uBlock Origin's cookie filters hide or block
  the question. Rules in those lists that click a button or store a consent are left out, so Xenon never agrees
  on your behalf; on the few sites that need an answer the pop-up stays.
* **Forget this site when I close it** (per site). When the last tab of a site closes, Xenon quits, or the next
  start after a crash, these are deleted for the site and its subdomains: cookies, local storage, IndexedDB,
  cache storage, service workers. If a tab goes on to another site, the data stays 5 more minutes, so that
  signing in through another site works. Not deleted: history, saved passwords, permissions, cached files (images,
  scripts), and what embedded frames from other companies stored while inside the site.
* **Always use secure connections** (on by default). Chromium's HTTPS-only mode with Xenon's own question.
  Sites that only offer http ask first, and one whose https never answers takes a few seconds to do so. Local network addresses, `localhost` and `.onion` are exempt. "Continue without encryption" lasts until
  Xenon closes (private windows: until the last one closes). Certificate checks are never relaxed.
* **Page translation**. The text is translated by a program on your PC, in a process of its own that has no way to the
  internet, and is never sent, stored or logged. In Tor windows Xenon does not download language packs, because its own
  downloads do not go through Tor; packs you already have work there.
* **Supporter key**. Only when you enter or remove one, Xenon asks `xenonbrowser.pages.dev` once: it sends the key and a fingerprint
  made from this PC's system number (SHA-256, cut to 16 bytes). The server keeps fingerprints of both, the supporter number and the
  time, so that one key works on one PC. For a bought key it asks Gumroad whether the key is genuine. Afterwards the pack works offline.
* **Phone**. Only while a phone is paired, Xenon listens on port 47911 of this computer. Whoever does not have the key from the QR code
  gets 22 bytes and no answer. Bookmarks, addresses and titles of open tabs, and (only if you allow it) passwords go to your phone
  directly over your network, encrypted with XChaCha20-Poly1305. The key is protected by your Windows account.
* **Sync**. Xenon only writes one file to the folder you chose; whoever stores that folder sees its size and when it
  changes, not what is in it. It is encrypted with XChaCha20-Poly1305, with a key made from your passphrase by Argon2id
  (64 MB, 3 passes). On Windows the key is kept encrypted for your Windows account, so anyone who can use your account can
  open the file. The format has not been reviewed by an outside expert.
* **Accounts**. Each has its own cookies, storage and cache on disk, so a site cannot tell from those that two
  accounts are the same person; it still sees the same IP address and device. History, bookmarks and saved
  passwords are shared. Forgetting a site and clearing browsing data reach every account. A removed account is
  signed out at once and its folder deleted at the next start.

## Not covered yet

* No independent audit, and no measurement on Windows yet.
