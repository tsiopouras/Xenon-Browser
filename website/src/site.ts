// Everything the page says about Xenon lives here, so numbers and links are edited in one place.

export const VERSION = '1.6.0'

// Direct downloads, put there by scripts/publish-downloads.sh.
export const DOWNLOAD_URL = 'https://xenon-download.pages.dev/Xenon-Setup.exe'
export const PORTABLE_URL = 'https://xenon-download.pages.dev/Xenon-Windows.zip'
export const LINUX_URL = 'https://xenon-download.pages.dev/Xenon-Linux.deb'
export const ANDROID_URL = 'https://xenon-download.pages.dev/Xenon-Android.apk'
export const CHECKSUMS_URL = 'https://xenon-download.pages.dev/SHA256SUMS.txt'
export const GITHUB_URL = 'https://github.com/tsiopouras/xenon-browser'

export const INSTALLER_SIZE = '151 MB'
export const PORTABLE_SIZE = '210 MB'
export const LINUX_SIZE = '133 MB'
export const ANDROID_SIZE = '10 MB'
export const ANDROID_VERSION = '0.1.0'

export const C = {
  bg: '#09070F',
  surface: '#171020',
  purple: '#7138B8',
  violet: '#B99AEF',
  white: '#FFFFFF',
  muted: 'rgba(222, 214, 240, 0.62)',
  faint: 'rgba(222, 214, 240, 0.56)',
  line: 'rgba(185, 154, 239, 0.14)',
}

export const display = "'Sora', 'Inter', sans-serif"
export const body = "'Inter', sans-serif"

// Measured by us: same Linux test machine, Chrome for Testing 158 (same Chromium version) as control,
// summed memory (PSS) of all processes. See docs/PERFORMANCE.md and docs/PRIVACY.md in the repository.
export const MEASURED = {
  idle: { xenon: 424, chrome: 475 },
  processes: { xenon: 9, chrome: 15 },
}
