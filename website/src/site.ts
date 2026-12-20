// Everything the page says about Xenon lives here, so numbers and links are edited in one place.

export const VERSION = '1.3.0'

// Direct download of the installer (GitHub release asset).
export const DOWNLOAD_URL = 'https://github.com/tsiopouras/xenon-browser/releases/latest/download/Xenon-Setup.exe'
export const PORTABLE_URL = 'https://github.com/tsiopouras/xenon-browser/releases/latest/download/Xenon-Windows.zip'
export const RELEASES_URL = 'https://github.com/tsiopouras/xenon-browser/releases/latest'
export const GITHUB_URL = 'https://github.com/tsiopouras/xenon-browser'

export const INSTALLER_SIZE = '149 MB'
export const PORTABLE_SIZE = '206 MB'

export const C = {
  bg: '#09070F',
  surface: '#171020',
  purple: '#7138B8',
  violet: '#B99AEF',
  white: '#FFFFFF',
  muted: 'rgba(222, 214, 240, 0.62)',
  faint: 'rgba(222, 214, 240, 0.42)',
  line: 'rgba(185, 154, 239, 0.14)',
}

export const display = "'Sora', 'Inter', sans-serif"
export const body = "'Inter', sans-serif"

// Measured by us: same Linux test machine, Chrome for Testing 158 (same Chromium version) as control,
// summed memory (PSS) of all processes. See docs/PERFORMANCE.md and docs/PRIVACY.md in the repository.
export const MEASURED = {
  idle: { xenon: 248, chrome: 507 },
  fiveTabs: { xenon: 264, chrome: 503 },
  processes: { xenon: 6, chrome: 15 },
}
