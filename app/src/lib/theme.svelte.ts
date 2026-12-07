// Theme: System / Light / Dark. `system` follows the OS live via prefers-color-scheme.
// The effective theme is written to <html data-theme>, and the native window theme is kept
// in sync so the frame, the WebView scrollbars and the Rust-side window background match.
//
// /theme-boot.js reads the same localStorage key raw (a bare string, not JSON) before the
// first paint. The choice is also saved in settings.json (key "theme") so Rust can create
// new windows with the right background, and so every open window follows a change.
import { getCurrentWindow } from '@tauri-apps/api/window';

export type ThemeMode = 'system' | 'light' | 'dark';

const KEY = '3dv.theme';
const media = window.matchMedia('(prefers-color-scheme: dark)');

export function isThemeMode(v: unknown): v is ThemeMode {
  return v === 'system' || v === 'light' || v === 'dark';
}

function readMode(): ThemeMode {
  try {
    const v = localStorage.getItem(KEY);
    return isThemeMode(v) ? v : 'system';
  } catch {
    return 'system';
  }
}

/** Viewport colours per theme. Dark matches the native thumbnails' background. */
export const VIEWPORT = {
  dark: { background: '#1a1a1a', gridMajor: 0x444444, gridMinor: 0x262626 },
  light: { background: '#e3e4e6', gridMajor: 0x9a9ca0, gridMinor: 0xc6c8cb },
} as const;

class Theme {
  mode = $state<ThemeMode>(readMode());
  systemDark = $state(media.matches);
  effective = $derived<'light' | 'dark'>(this.mode === 'system' ? (this.systemDark ? 'dark' : 'light') : this.mode);

  constructor() {
    media.addEventListener('change', (e) => (this.systemDark = e.matches));
  }

  /** Sets the mode; `remember` writes localStorage (the boot script's copy). */
  set(mode: ThemeMode, remember = true) {
    this.mode = mode;
    if (!remember) return;
    try {
      localStorage.setItem(KEY, mode);
    } catch {
      // not remembered
    }
  }

  /** Applies the theme to the document and the native window; call from an $effect. */
  apply() {
    document.documentElement.dataset.theme = this.effective;
    try {
      getCurrentWindow()
        .setTheme(this.mode === 'system' ? null : this.mode)
        .catch(() => {});
    } catch {
      // not under Tauri
    }
  }
}

export const theme = new Theme();
