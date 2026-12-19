# Performance

## Measured

Linux harness: Xvfb, software rendering, 4 vCPU, a release build of the same code as Windows.
Memory is the summed PSS of all processes (`/proc/<pid>/smaps_rollup`), read 8–10 s after load.

| | Xenon 1.0.0 | Chrome for Testing 158.0.8127.88 |
|---|---|---|
| 1 tab, idle | 254 MB, 8 processes | 475 MB, 14 processes |
| 5 tabs (one local site) | 288 MB, 9 processes | 553 MB, 23 processes |
| Warm start until the page is titled (3 runs) | 286 / 307 / 364 ms | 285 / 271 / 316 ms |
| First-ever start (profile creation) | ~6.3 s | not measured |

Shields (bundled lists): 121 ms to build the engines on a background thread, about 20 MB, and
2.0 µs per request (10,000 lookups in 20 ms).

**Not measured:** Windows, battery, scrolling frame times, installer download time, or comparisons with
Edge, Firefox or Brave. Treat the table as an indication of Xenon's overhead over the same engine, not as
a Windows benchmark.

## Lightweight by design

* Inactive tabs unload after 30 minutes by default (configurable), and restored tabs load only when opened.
* Shields add no per-request hook at all when switched off. The malware list is the domain variant
  (42 KB rather than 26 MB), which cut Shields' memory from 52 MB to 20 MB.
* Tor (Arti) is a separate executable, started only when a Tor window opens.
* UI updates are coalesced to one per frame, and there is no polling: everything is event-driven
  except a 60 s maintenance timer (tab unloading, stats flush).
* Page loads change history and settings in memory and are flushed periodically, not on every navigation.
* `Xenon.dll` is 3.8 MB, built with fat LTO, `codegen-units = 1`, `panic = "abort"` and stripping.
