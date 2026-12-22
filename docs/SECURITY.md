# Security

* **Chromium security stays on.** The sandbox (via CEF's bootstrap), site isolation and certificate
  verification are all active. Xenon never bypasses TLS errors.
* **No telemetry.** Xenon sends nothing about you, and Chromium crash reporting is not configured.
  Chromium's background traffic to Google is switched off; [PRIVACY.md](PRIVACY.md) has the measured
  before/after. The requests Xenon itself makes are filter-list updates (easylist.to,
  malware-filter.gitlab.io) every 4 days, a daily look for a new version unless switched off, and search suggestions to your chosen engine only if enabled,
  never from private or Tor windows. Chromium's component updater (CRLSet, Widevine) is opt-in.
* **The xenon:// API** answers only Xenon's own pages: the requesting frame must be a `xenon://` page
  and no foreign `Origin` is accepted. Websites cannot link into `xenon://` pages, and `xenon://ui` cannot
  load in a tab. All pages carry a strict CSP (`default-src 'self'`, `frame-ancestors 'none'`).
  Tested: a website's `fetch` to the API fails, and a no-cors POST does not run the action.
* **Password vault.** The key is Argon2id(master password, 16-byte random salt, 64 MiB, 3 passes). Data is
  sealed with XChaCha20-Poly1305 and a fresh 24-byte nonce per write, and the file is written atomically.
  The key and decrypted secrets are zeroized on lock. The vault auto-locks after inactivity (default 15 min).
  Revealing a stored password asks for the master password again. Copied passwords are cleared from the
  clipboard after 30 s. Lists sent to the vault page contain no passwords. Tested: the on-disk file contains
  none of the stored usernames' sites, passwords or notes in plaintext.
* **Autofill** fills the first saved login for the page's origin into the main frame, the way other
  browsers do; page scripts can read filled fields. Saving is offered only in normal windows.
* **Updates** are on by default; the first start asks. The installer comes only from `xenon-download.pages.dev` over HTTPS and must match
  `SHA256SUMS.txt`, checked after the download and again right before it runs; versions never go down.
  That checksum comes from the same site, so it catches damaged files, not someone who took over that site or its Cloudflare or GitHub account.
* **Downloads** go to the chosen folder with sanitized names and are never overwritten. "Delete file"
  only deletes files recorded as completed downloads, after confirmation.
* **Tor windows** use a fixed SOCKS5 proxy to Arti (remote DNS), with WebRTC limited to proxied traffic and
  no network prediction. If Arti is down, requests fail and never go direct. Tor windows are not Tor Browser
  and are not fingerprinting-resistant.
* **VPN.** Xenon never claims protection it cannot see. The state comes from the Windows service manager,
  and connecting requires a UAC prompt.
* **Default browser.** Xenon registers per user, then Windows asks the user to choose; Xenon does not
  bypass that consent. The shell command uses `--single-argument %1`, so a crafted link cannot inject switches.
