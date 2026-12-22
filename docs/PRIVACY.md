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
* Your search engine: when you search, and while typing if *search suggestions* is on (never in private or Tor windows).
* `easylist.to`, `malware-filter.gitlab.io` and `raw.githubusercontent.com` (uBlock Origin lists, Brave's scriptlets) every 4 days, for filter-list updates.
* `api.github.com` and `github.com` (with its `githubusercontent.com` download hosts): once a day if you turned on *Update automatically*, or when you press *Check now*. No cookies are sent.
* Favicons of open tabs, from the site that declared them.
* `clients2.google.com` (and Google's download servers it redirects to), only when you install an extension from the Chrome Web Store.

## Not covered yet

* **Fingerprinting protection** (canvas, audio, fonts, screen and similar). Brave randomises these; Tor Browser
  and Mullvad Browser make everyone look the same. Xenon does neither yet, which matters most in Tor windows.
* **HTTPS-only mode** is not switched on.
* No independent audit, and no measurement on Windows yet.
