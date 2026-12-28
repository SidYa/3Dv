// The viewer's preferences, kept in settings.json by the Rust side (get_settings /
// set_settings). Every change is applied at once and saved; Rust re-broadcasts it as
// `settings-changed`, so every open viewer window follows it.
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { isThemeMode, theme, type ThemeMode } from './theme.svelte';

export type Lang = 'en' | 'ua';
/** Caps the canvas pixel ratio: fewer pixels to shade on high-DPI screens. */
export type Quality = 'performance' | 'balanced' | 'quality';

export const QUALITY_PIXEL_RATIO: Record<Quality, number> = {
  performance: 1,
  balanced: 1.5,
  quality: 2,
};

export const LIGHT_LEVEL_COUNT = 4;

interface Values {
  lang: Lang;
  theme: ThemeMode;
  /** null: the theme's viewport colour. */
  bgColor: string | null;
  autoRotate: boolean;
  wireframe: boolean;
  showGrid: boolean;
  singleWindow: boolean;
  lightLevel: number;
  quality: Quality;
  antialias: boolean;
  showInfo: boolean;
}

const HEX = /^#[0-9a-f]{6}$/i;

/** One stored value, checked; undefined when missing or malformed. */
function parse<K extends keyof Values>(key: K, v: unknown): Values[K] | undefined {
  switch (key) {
    case 'lang':
      return (v === 'en' || v === 'ua' ? v : undefined) as Values[K];
    case 'theme':
      return (isThemeMode(v) ? v : undefined) as Values[K];
    case 'bgColor':
      return (v === null || (typeof v === 'string' && HEX.test(v)) ? v : undefined) as Values[K];
    case 'lightLevel':
      return (Number.isInteger(v) && (v as number) >= 0 && (v as number) < LIGHT_LEVEL_COUNT ? v : undefined) as Values[K];
    case 'quality':
      return (v === 'performance' || v === 'balanced' || v === 'quality' ? v : undefined) as Values[K];
    default:
      return (typeof v === 'boolean' ? v : undefined) as Values[K];
  }
}

function systemLang(): Lang {
  const l = (navigator.language || '').toLowerCase();
  return l.startsWith('uk') || l.startsWith('ua') ? 'ua' : 'en';
}

class Prefs {
  lang = $state<Lang>(systemLang());
  bgColor = $state<string | null>(null);
  autoRotate = $state(false);
  wireframe = $state(false);
  showGrid = $state(true);
  singleWindow = $state(true);
  lightLevel = $state(0);
  quality = $state<Quality>('quality');
  antialias = $state(true);
  showInfo = $state(false);

  get theme(): ThemeMode {
    return theme.mode;
  }

  /** Writes of this window whose settings-changed echo has not come back yet, per key. */
  private pending = new Map<string, number>();

  /** Takes one pending write of the key off; false when there was none. */
  private settle(key: string) {
    const n = this.pending.get(key) ?? 0;
    if (n > 1) this.pending.set(key, n - 1);
    else this.pending.delete(key);
    return n > 0;
  }

  /** echo: a broadcast, possibly this window's own and older than what it shows now. */
  private assign(patch: Record<string, unknown>, echo = false) {
    for (const [k, raw] of Object.entries(patch)) {
      if (!(k in DEFAULT_KEYS)) continue;
      if (echo && this.settle(k)) continue;
      const key = k as keyof Values;
      const v = parse(key, raw);
      if (v === undefined) continue;
      if (key === 'theme') theme.set(v as ThemeMode);
      else (this as any)[key] = v;
    }
  }

  /** Loads settings.json and follows changes made in other windows. */
  async load(): Promise<void> {
    const stored = await invoke<Record<string, unknown> | null>('get_settings').catch(() => null);
    if (stored) {
      // settings.json from before the theme setting: keep a saved custom background only
      // if it is not the old fixed default, so the viewport follows the theme.
      if (stored.bgColor === '#1a1a1a' && stored.theme === undefined) delete stored.bgColor;
      this.assign(stored);
    }
    listen<Record<string, unknown>>('settings-changed', (e) => this.assign(e.payload ?? {}, true)).catch(() => {});
  }

  set<K extends keyof Values>(key: K, value: Values[K]) {
    if (key === 'theme') theme.set(value as ThemeMode);
    else (this as any)[key] = value;
    this.pending.set(key, (this.pending.get(key) ?? 0) + 1);
    // Not sent: no echo will come for it.
    invoke('set_settings', { patch: { [key]: value } }).catch(() => this.settle(key));
  }
}

const DEFAULT_KEYS: Record<keyof Values, true> = {
  lang: true,
  theme: true,
  bgColor: true,
  autoRotate: true,
  wireframe: true,
  showGrid: true,
  singleWindow: true,
  lightLevel: true,
  quality: true,
  antialias: true,
  showInfo: true,
};

export const prefs = new Prefs();
