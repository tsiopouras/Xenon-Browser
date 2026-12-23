# Changelog

## 1.9.1 (not released yet)

* The supporter pack: looks for people who pay for Xenon's development. A window colour that follows the time of day or the song in the
  Music panel, six moving start pages, five clocks, three layouts, twelve icons, and your number on the About page. A key works on one
  PC at a time: Xenon asks the key server once when you enter it, and never again. Privacy, safety and every other feature stay free.

## 1.8.0 (2026-12-23)

* Sign-in codes: a login can hold the key for two-step sign-in. Xenon shows the code, copies it and fills it in on the page.
* Check for leaks: tells which saved passwords are in known data leaks. Only 5 characters of a fingerprint leave the computer.
* Music in the side panel (main menu, or Alt+Shift+B): free songs from Audius, and YouTube through Rustify on the same PC, with
  the code of its “Stream to my phone”. Keeps playing while the panel is closed.
* Email aliases: a new address for every site with DuckDuckGo, SimpleLogin or addy.io, from the password page or by right-clicking a field.
* Your phone: pair Xenon on Android with a QR code (Settings, Phone). Bookmarks and open tabs are the same on both, and passwords
  go to the phone if you allow it. Directly over your own Wi-Fi, encrypted, without an account or a server.

Android 0.3.0:
* Sync with your PC, its open tabs, and its passwords behind your fingerprint or PIN.
* Tor (menu): onion sites, and pages that connect through Tor or not at all. Your other tabs wait until you leave.

## 1.7.0 (2026-12-23)

Stricter from the start, for new installs (existing settings stay as they are):
* Search suggestions are off: what you type is not sent to Google before you press Enter.
* Always use secure connections is on.
* Automatic updates are on. The welcome screens still ask, and nothing is sent before that.

Privacy, tested with the pages of privacytests.org (tests/privacy):
* Third-party cookies were still sent with some requests although they were blocked. Now they are not.
* Addresses of websites are looked up encrypted (Quad9; Settings › Privacy). A name only your own network knows can still be looked up.
* The cache is emptied when Xenon closes. Screen, keyboard, processor, memory, graphics card and system version look the same for everyone.
* A tab's name no longer goes along to the next site, and more tracking is cut from links.
* Maximum privacy: signed out at every close, UTC as time zone, no referrer, and sites kept in separate processes.
* The lock showed on certificate warnings and error pages. Tor windows opened addresses of this computer directly.

Fixes:
* A page of Xenon could open dead, without its content and without saving anything: the welcome screens, the start page,
  most likely also the empty menus of earlier versions. Xenon refused the first request of a page Chromium had not named yet.
* Switching tab hiding or compact mode off could leave the page lying over the bar, or an empty strip beside it.
* The tab strip scrolls when it is full, tabs can be dropped behind another, a new tab no longer shows the last address, and
  shortcuts work right after using a menu.
* The master password was readable while typing it to view a login or change it. A password kept with Save before the vault
  existed is now saved once it does. Dialogs close with Escape and confirm with Enter.
* Turning compact mode off could make tabs and window buttons disappear.
* Hidden tabs at the top come out only at the very edge, and no longer push the close button under the pointer.
* The question before leaving a page with unsaved changes is a bar in the window. History, downloads and settings open once.
* Save page as asks where to. The search field on the start page understands addresses like the address bar.
* Icons only: the tabs and the + are in the middle, without a stray scroll bar.

## 1.6.0 (2026-12-22)

New:
* Xenon for Linux: a package for Debian, Ubuntu, Mint and the like.
* Page restoration: a tab that comes back after a restart, a crash, having been unloaded or closed is scrolled to where it
  was, still holds what you typed, and its Back and Forward go on where they were. Passwords, card numbers and codes are
  never kept; typed text is encrypted for your Windows account and can be turned off (Settings › General).
* When Xenon was not closed (a crash, or the PC was turned off), it offers to bring your tabs back.
* Send to phone (main menu › This page, or right-click a link): a code on the screen that your phone's camera opens. No account, and
  nothing goes over the internet.
* Focus mode (start page, main menu or command bar): for 15 to 90 minutes the sites on your list do not open. Tabs already
  on them wait, and return where they were when the time is up. The list is in Settings › Focus mode.
* Listen (main menu › This page, or command bar): reads the article, or the text you selected, aloud and marks the sentence
  it is at. Uses the voices of your computer; nothing is sent anywhere. Works in reader mode too.
* Highlights and notes: select text, then right-click › Highlight or Alt+Shift+H. It is still marked on your next visit; click
  it to add a note, change the colour or remove it. All of them are under Bookmarks › Highlights and notes.
* Screenshot (Ctrl+Shift+S): the whole page, also below the screen, in a small editor to cut out a part, draw, point at
  things and cover private ones for good. Nothing is saved until you press Save.
* Save for offline (main menu › This page): keeps a page with its pictures to read without internet, under Offline pages. If
  a page cannot be reached and you have a copy, Xenon offers it.
* Themes (Settings › Appearance): seven ready ones or your own colour for the window, any accent colour, and your own picture
  on the start page. Text stays readable with every colour. Save a theme as one small file to share it.

Fixes:
* Closing Xenon while a link preview was open could leave it running.
* Pages without a background of their own had black text on a dark background while Xenon was dark.
* With tabs on the side, the Private and Tor labels covered the address.

Privacy:
* Chromium 158 brings an extension called "Gemini in Chrome" that Google's websites can talk to, and it was running in Xenon.
  It is left out now, with everything else of its kind.

## 1.5.0 (not released on its own: part of 1.6.0)

New:
* Pop out video: a button appears in the address bar while a video plays; the video then floats above
  your other windows. Also in the menu, on right-click and as Alt+Shift+O. Not for players embedded from another site.
* Command bar (Ctrl+Shift+P or the main menu): type to jump to an open tab, bookmark, history page or
  setting, or to run any browser action by name. Anything else is opened as an address or searched.
* Updates: if you say yes in the setup or in Settings › About, Xenon checks its download site once a day, downloads and
  verifies the new version, and "Restart to update" brings your windows and tabs back. *Check now* does it by hand.
* Hide cookie pop-ups (on by default, Settings › Shields): the question is hidden, never answered. A few sites only
  let you in after an answer; there the pop-up stays.
* Forget this site when I close it (shield button): when its last tab closes, or Xenon does, the site's cookies and
  stored data are deleted. The list is in Settings › Privacy.
* Always use secure connections (off by default, Settings › Privacy): every site opens over https, and Xenon asks
  before going on without it. Devices on your own network and onion sites are left alone.
* Peek: Shift+click a link (or right-click › Peek at link) to open it in a preview over the page. Esc or a
  click outside closes it; buttons turn it into a tab, as it is, or open it in split view (Alt+Shift+T: as a tab).
  Shift+click used to open a new window; that stays in the right-click menu.
* Workspaces: keep several named, coloured sets of tabs in one window and switch between them. They come back
  after a restart whatever "On startup" is set to; closing a window keeps its workspaces (main menu › Workspaces › Reopen).
* Tab groups: give tabs a shared name and colour and fold them away with a click on the label. The tab you are on
  stays visible, and groups come back after a restart.
* Reader mode: a button in the address bar, F9 or the main menu shows just the article (title, author, text, images,
  code, tables) over the page. Text size, width, font and colours (like Xenon, light, sepia, dark) are remembered. Esc goes back to
  the page as you left it. Videos and embedded players are left out.
* Private translation: whole pages, translated on your PC with Mozilla's engine from Firefox. The page is never sent
  anywhere. Each language is downloaded once (14 to 38 MB; over 50 languages, going through English where needed), after asking. Use
  the button in the address bar, which appears on pages in another language, or Alt+Shift+L.
* Restyle this site (main menu › More tools): give a site its own page colour, link colour, font and text size, and
  click away the parts you do not want. Your look is there from the first moment on every visit; switch it off or remove it in
  the panel or in Settings › Appearance. Not in private or Tor windows.
* Sync between your PCs without a server: Settings › Sync keeps bookmarks, settings and, if you want, passwords in one
  file in a folder of yours (OneDrive, Dropbox, a USB stick), encrypted with a passphrase only you know. A forgotten passphrase
  cannot be recovered.
* Accounts: right-click a tab and choose Open in account to be signed in to the same site twice, side by side. Each
  account has its own cookies and saved data; links and previews opened from its tabs stay in it. Rename or remove
  them in Settings › Privacy.
* Tab usage (Shift+Esc, or main menu › More tools): the memory and processor use of every open tab and of Xenon as a
  whole, with Unload and Close buttons. Tabs that share a process share one figure.
* Memory limit (Settings › Performance, off by default): above 1, 2, 4 or 8 GB, Xenon unloads unused tabs one by one, the
  longest unused first, to stay near it. Tabs on screen, used in the last minute, playing, or holding typed text stay.
* Side panel (Alt+Shift+B; right-click a tab or link, or main menu › More tools): keep a chat, music or notes site open
  in a narrow column beside your tabs. Drag its edge to resize it. A closed panel's page unloads after 3 minutes unless
  it plays sound, holds typed text, or you chose Keep running.
* Tidy old tabs (off by default, Settings › Tabs): tabs not opened for a day, 3 days, a week or a month are closed
  and kept under History › Tidied tabs. Pinned and grouped tabs and pages with unsaved typing stay.
* Mouse gestures (off by default, Settings › Mouse gestures): hold the right button, drag and release to go back or
  forward, open, close, reload or reopen a tab. Each can be changed; hold Shift, or list a site, to leave the right button to the page.

Fixes:
* On a busy PC the first menus could open empty for up to ten seconds. They are now loaded right after starting.
* If Xenon crashed or was ended in Task Manager with a Tor window open, Tor kept running in the background.
* Links to a part of Settings now open at that part.
* Choosing a folder for an unpacked extension crashed Xenon.
* The first letters typed in the address bar after starting Xenon could get lost.
* Xenon's menus work with the keyboard (arrows, Enter, shortcuts) from the first time they open.
* Shortcuts work again right after closing a menu with Esc (before, not until you clicked the page).
* Closing one of several windows after using a menu in it could crash Xenon.
* The address bar no longer suggests tabs of private windows in normal windows, or the other way round.
* The installer unpacks first and swaps the files afterwards, so a full disk no longer leaves a broken Xenon.
* A window could stay open on Exit after typing in the address bar, and Exit with several windows
  only remembered the last one.
* A menu could vanish the moment it opened.
* Tabs show the site's own icon (they only ever showed a letter). The tab fetches it itself, so in Tor windows it comes through Tor.
* Choosing a file or folder in Xenon's own pages did nothing.
* With the side bar on the right, menus and suggestions opened at the left edge of the window.
* Ads and pop-ups that a page adds late are now hidden at once, and filter rules that restyle a page (`:style`) work.
* When a page could not be opened, the address bar kept showing the previous site's address.

## 1.4.0 (2026-12-20)

Extensions:
* Chrome extensions, run by Xenon itself in Rust: content scripts, background scripts (MV2 pages and MV3
  service workers, run as hidden pages), popups, options pages, storage, messaging, badges and the tabs/scripting/runtime APIs most
  extensions use.
* Install from the Chrome Web Store (paste the link), from a .crx or .zip file, or load an unpacked folder
  (with Reload for extension developers).
* Make your own: Extensions › Create your own: pick the sites, write JavaScript and/or CSS, save.
  Edit it any time.
* Extension buttons sit in the toolbar; popups open under them.

Privacy:
* Fingerprinting protection: tiny per-site, per-session noise in canvas, WebGL and audio readouts.
* Global Privacy Control (Sec-GPC header and navigator.globalPrivacyControl), on by default.
* Optional: clear cookies and site data on exit.

Helium-style extras:
* Address-bar shortcuts: `!yt`, `!w`, `!gh`, `!r`, `!a`, `!maps`, `!i`, `!so`, `!mdn`, `!npm`,
  `!crates`, `!ddg`, `!g`, e.g. `!yt lofi`.
* Optional: Ctrl+Tab goes to the last used tab.
* Tab menu: Close tabs to the left, Unload to free memory.

Fixes:
* Unload inactive tabs: idle time now counts from when you leave a tab, not from when you opened it, and
  both halves of a split view stay loaded. Tabs that play sound or hold unsaved typing are kept.

## 1.3.0 (2026-12-20)

New:
* Split view: two tabs side by side (tab menu › Split view with current tab / Open new tab in split
  view / End split view). Clicking into a half makes it the current tab.
* Tab layouts: Top, Left, Right, or Icons only (a favicon column that opens on hover), chosen in the new
  setup or Settings › Appearance. Optional *Liquid tab*: the current tab sits under a glass pane that
  glides between tabs.
* Step-by-step first-run setup with smooth transitions.
* Redesigned Settings: side navigation, grouped cards, smooth scrolling.
* Xenon's own crash page for crashed or out-of-memory tabs.
* New logo.

Shields (ad blocking) now actually blocks the hard cases:
* uBlock Origin's lists (filters, quick fixes, unbreak, privacy, badware) next to EasyList/EasyPrivacy.
* uBlock Origin's scriptlets and redirect resources (built from its source by
  scripts/build-ubo-resources.py), so `##+js(...)` rules, YouTube's included, work.
* Scriptlets are inlined so strict page Content Security Policies cannot block them.
* New Shields panel: per-page count, site switch, totals.

Lighter (measured, docs/PERFORMANCE.md): 1 tab 256 → 248 MB, 5 tabs 296 → 264 MB, 11 → 7 processes:
no spare renderer, one renderer per site, navigation predictor / prerender / prewarm / AI services off.
Chrome for Testing 158 in the same scenarios: ~507 / ~503 MB. (Corrected in 1.5.0: these Xenon totals left out its main process; see docs/PERFORMANCE.md.)

Fixes:
* Ctrl/middle-click opens links in a background tab (Shift-click: new window).
* Escape leaves full screen (videos and F11).
* No white flash when opening pages; Xenon pages fade in.
* Search is Google; Tor windows search with DuckDuckGo's onion service. Chromium's internal engine stays
  quiet so it no longer pings google.com/async/folae at startup.
* Bold start-page clock, site icons on start-page tiles, more room around the new-tab button.

## 1.2.0 (2026-12-19)

Fixes:
* Closing one tab no longer closes every tab and the app on Windows. Xenon now handles CEF's close
  request per tab; only closing the window (or its last tab) closes the window.
* Menus (main menu, tab menu, Shields menu, bookmark folders) are drawn by Xenon inside the window,
  anchored to their button, instead of as native popups placed in screen coordinates that drifted on
  scaled displays. They close on outside click, Escape, or a second click on their button, and support
  arrow keys. Submenus open in place.
* .onion addresses load in Tor windows: typed onion addresses use http:// (onion services are encrypted
  end to end by Tor and mostly serve only http), and Chromium's automatic HTTPS upgrade skips .onion
  hosts in Tor windows. Other sites in Tor windows are still upgraded.
* First-run bookmark import lists every installed browser profile (Chrome, Edge, Brave, Vivaldi, Opera,
  Opera GX, Yandex, Arc, Chromium, Thorium and their beta/dev channels, each profile by name) and the
  Firefox family (Firefox, Waterfox, LibreWolf, Floorp, Zen, from their automatic bookmark backups).
  Browsers are chosen with checkboxes that can be unselected, then imported together.
* The toolbar now resizes when its content changes height (the find bar and info bars were clipped).

New:
* *Hide tabs until needed* (Settings › Appearance, or the main menu): with tabs on top the tab row folds
  away until the mouse is over the toolbar; with tabs on the side the side bar shrinks to a thin edge
  that opens when the mouse reaches it.
* Opening an .onion address in a normal or private window offers to open it in a Tor window.
* *Check for updates* (Settings › Privacy, off by default): once a day asks GitHub's releases API whether
  a newer Xenon exists and shows an info bar with a download link.

## 1.1.0 (2026-12-19)

Privacy:
* No background requests to Google while idle. Measured with Chromium's network log: before, six Google
  hosts in 45 s; after, none (apart from the Linux-only spellcheck dictionary). Disabled: pings, domain
  reliability, network time, Google search warm-up/prefetch/preconnect, optimization hints, autofill
  server and media-router discovery; Chromium's internal default search engine follows Xenon's setting.
* Chromium component downloads (Widevine, CRLSet) are now opt-in: *Settings › Privacy*.
* Click-tracking parameters (`utm_*`, `fbclid`, `gclid`, `msclkid` and others) are stripped from every navigation.
* No DNS prefetch or preconnect to sites you have not opened.
* The bookmarks bar and manager no longer fetch favicons from every bookmarked site.
* Bundled filter lists are no longer re-downloaded right after installation.
* New docs/PRIVACY.md.

## 1.0.0 (2026-12-19)

* First release: Xenon's own frameless interface (pill tabs on top or on the side, address capsule,
  quick-tile Settings) on Chromium 158 / CEF 158.0.7.
* Rust implementations of bookmarks, history, downloads, password vault, permissions, find, shortcuts,
  session restore and tab unloading.
* Shields (adblock-rust with EasyList, EasyPrivacy, URLhaus and phishing lists), private windows,
  Tor windows (Arti 2.9.0), WireGuard VPN control.
* Dark pages (forced dark mode for websites and Xenon's bars).
* Windows integration: per-user browser registration, NSIS installer, portable zip.
