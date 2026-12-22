# Performance

## Measured

Linux harness: Xvfb, software rendering, 4 vCPU, the same code as Windows. Fresh profiles.
Memory is the summed PSS of every process that runs the program's file (`tests/harness/pss.py`, which goes by
`/proc/<pid>/exe`): one tab read 19 s after start, five tabs read 15 s after opening four local pages next to the
start page. Four runs of Xenon, three of Chrome.

| | Xenon 1.5.0 | Chrome for Testing 158.0.8127.88 |
|---|---|---|
| 1 tab, idle | 423 to 425 MB, 9 processes | 473 to 477 MB, 15 processes |
| 5 tabs (start page + four pages of one local site) | 447 to 451 MB, 9 processes | 487 to 495 MB, 17 processes |

That is about a tenth less than Chrome.

**Second correction (2026-12-22):** for a few hours this page gave 391 to 396 MB and 412 to 417 MB. The same build measured
again that afternoon gave 419 and 442 MB in every run, while Chrome stayed the same. The reason was not found, so the higher
numbers count. The final 1.5.0 adds 5 MB for menus that are loaded before they are needed.

**Correction (2026-12-22):** earlier versions of this page gave 248 and 264 MB, "half of Chrome". The script looked
for processes by the name they were started with and missed Xenon's main process (about 130 MB) and one more. Chrome
was counted in full. The figures under "What the lightweight switches bought" come from that script: they leave the
main process out, so only the differences between them mean something.

These totals include Shields (EasyList, EasyPrivacy, uBlock Origin's lists and scriptlets, malware
lists), which live in the browser process.

### What the lightweight switches bought (measured one by one, same scenarios)

| Change | 1 tab | 5 tabs |
|---|---|---|
| Before (1.2.0 defaults) | 256 MB, 7 processes | 296 MB, 11 processes |
| No spare renderer kept warm (`SpareRendererForSitePerProcess` off) | −8 MB, −1 process | −7 MB, −1 process |
| One renderer per site (`--process-per-site`; different sites stay isolated) | ±0 | −25 MB, −3 processes |
| Navigation predictor, prerender, prewarm, ad tagging, fenced frames, AI/lens/caption services off | ±0 (less CPU per page) | ±0 |
| Back-forward cache off: **not adopted** (no gain here, slower Back) | ±0 | ±0 |
| All adopted together | **248 MB, 6** | **264 MB, 7** |

Earlier (Xenon 1.0.0, a different five-tab set): 254 MB / 288 MB against Chrome's 475 MB / 553 MB.
Warm start until the page is titled was 286 / 307 / 364 ms against Chrome's 285 / 271 / 316 ms.

**Not measured:** Windows, battery, scrolling frame times, installer download time, or comparisons with
Edge, Firefox or Brave. Treat the table as an indication of Xenon's overhead over the same engine, not as
a Windows benchmark.

## Lightweight by design

* Inactive tabs unload after 30 minutes by default (configurable), and restored tabs load only when opened.
* Shields add no per-request hook at all when switched off. Lists are combined into one engine per
  category, and scriptlet resources are loaded once (into the ad engine), not per list. The malware list
  is the domain variant (42 KB rather than 26 MB).
* The cookie pop-up lists add a 1.4 MB engine and about 0.06 ms per page; the whole browser with and without them
  measured the same (336 to 341 MB with, 340 MB without, debug build).
* Tor (Arti) is a separate executable, started only when a Tor window opens.
* UI updates are coalesced to one per frame, and there is no polling: everything is event-driven
  except a 60 s maintenance timer (tab unloading, stats flush).
* Page loads change history and settings in memory and are flushed periodically, not on every navigation.
* `Xenon.dll` is 3.8 MB, built with fat LTO, `codegen-units = 1`, `panic = "abort"` and stripping.
