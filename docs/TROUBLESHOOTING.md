# Troubleshooting

* **A link from another app opens a new Xenon window instead of a tab.** The running Xenon receives the link
  through Chromium's single-instance relaunch and opens it as a tab in the focused window. If Xenon was
  started with a different profile, that profile's instance handles it.
* **Xenon is not offered as a default browser.** Run `Xenon.exe --register-browser` once (the installer does
  this), then *Settings › General › Make default*, which opens Windows *Default apps*.
* **The Tor window says "Failed".** Check that `tor\arti.exe` exists in the install folder and that your network
  allows Tor. Arti's state is kept in `%LOCALAPPDATA%\Xenon\Profiles\<p>\tor`.
* **"WireGuard for Windows is not installed".** Install it from wireguard.com/install, then import a `.conf`.
* **A site breaks with Shields.** Use the shield button › Shields up for this site (uncheck), or
  right-click › Shields for this site.
* **A site looks wrong with Dark pages.** Add it under *Settings › Appearance › Keep these sites light*.
* **Graphics glitches.** *Settings › Performance ›* turn off hardware acceleration, then restart.
* **Forgot the vault master password.** It cannot be recovered; the vault is encrypted with it. Delete
  `vault.json` in your profile folder to start over (all saved passwords are lost).
* **Reset Xenon.** Close it and delete `%LOCALAPPDATA%\Xenon` (this deletes all data).
