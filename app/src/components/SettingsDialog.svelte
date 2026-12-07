<script lang="ts">
  // Settings (O, or the gear in the title bar): applied at once and remembered, Close only
  // closes. Sections in a list on the left as in Farba; the last one shown is remembered.
  import { getVersion } from '@tauri-apps/api/app';
  import { invoke } from '@tauri-apps/api/core';
  import Dialog from './Dialog.svelte';
  import Icon from './Icon.svelte';
  import Switch from './Switch.svelte';
  import logo from '../../../core/icons/icon.png';
  import { prefs, type Lang, type Quality } from '../lib/prefs.svelte';
  import { theme, VIEWPORT, type ThemeMode } from '../lib/theme.svelte';

  let {
    t,
    onclose,
    onlicenses,
    onsetdefault,
  }: {
    t: Record<string, string>;
    onclose: () => void;
    onlicenses: () => void;
    onsetdefault: () => void;
  } = $props();

  const SECTIONS = [
    { id: 'appearance', label: 'section_appearance', icon: 'palette' },
    { id: 'viewer', label: 'section_viewer', icon: 'cube' },
    { id: 'performance', label: 'section_performance', icon: 'speed' },
    { id: 'system', label: 'section_system', icon: 'window' },
    { id: 'shortcuts', label: 'section_shortcuts', icon: 'keyboard' },
    { id: 'about', label: 'section_about', icon: 'info' },
  ] as const;
  type Section = (typeof SECTIONS)[number]['id'];

  const SECTION_KEY = '3dv.settings-section';
  function readSection(): Section {
    try {
      const s = localStorage.getItem(SECTION_KEY);
      if (SECTIONS.some((x) => x.id === s)) return s as Section;
    } catch {}
    return 'appearance';
  }
  let section = $state<Section>(readSection());
  function show(s: Section) {
    section = s;
    try {
      localStorage.setItem(SECTION_KEY, s);
    } catch {}
  }

  const THEMES: [ThemeMode, string, string][] = [
    ['system', 'theme_system', 'auto'],
    ['light', 'theme_light', 'sun'],
    ['dark', 'theme_dark', 'moon'],
  ];
  const LIGHTS = ['light_off', 'light_low', 'light_medium', 'light_high'];
  const QUALITIES: [Quality, string][] = [
    ['performance', 'quality_performance'],
    ['balanced', 'quality_balanced'],
    ['quality', 'quality_quality'],
  ];
  const HOTKEYS: [string, string][] = [
    ['Ctrl+O', 'key_open'],
    ['O', 'key_settings'],
    ['I', 'key_info'],
    ['Space', 'key_animation'],
    ['L', 'key_light'],
    ['R', 'key_reset'],
    ['W', 'key_wireframe'],
    ['G', 'key_grid'],
    ['F11', 'key_fullscreen'],
  ];

  let version = $state('');
  getVersion()
    .then((v) => (version = v))
    .catch(() => {});

  const themeBackground = $derived(VIEWPORT[theme.effective].background);
</script>

<Dialog title={t.settings} width={640} onsubmit={onclose} oncancel={onclose}>
  <div class="layout">
    <nav aria-label={t.settings}>
      {#each SECTIONS as s (s.id)}
        <button
          type="button"
          class:on={section === s.id}
          aria-current={section === s.id}
          data-autofocus={section === s.id ? '' : undefined}
          onclick={() => show(s.id)}
        >
          <Icon name={s.icon} size={16} />
          {t[s.label]}
        </button>
      {/each}
    </nav>

    <div class="page">
      {#if section === 'appearance'}
        <div class="item">
          <div class="text">
            <div class="name">{t.theme}</div>
            <div class="hint">{t.theme_hint}</div>
          </div>
          <div class="segmented" role="radiogroup" aria-label={t.theme}>
            {#each THEMES as [mode, label, icon] (mode)}
              <button
                type="button"
                role="radio"
                aria-checked={theme.mode === mode}
                class:on={theme.mode === mode}
                onclick={() => prefs.set('theme', mode)}
              >
                <Icon name={icon} size={14} />
                {t[label]}
              </button>
            {/each}
          </div>
        </div>
        <div class="item">
          <div class="text"><div class="name">{t.language}</div></div>
          <select value={prefs.lang} onchange={(e) => prefs.set('lang', e.currentTarget.value as Lang)}>
            <option value="en">English</option>
            <option value="ua">Українська</option>
          </select>
        </div>
      {:else if section === 'viewer'}
        <div class="item">
          <div class="text">
            <div class="name">{t.bg_color}</div>
            <div class="hint">{t.bg_color_hint}</div>
          </div>
          <div class="controls">
            <input
              class="color"
              type="color"
              title={t.bg_color}
              value={prefs.bgColor ?? themeBackground}
              oninput={(e) => (prefs.bgColor = e.currentTarget.value)}
              onchange={(e) => prefs.set('bgColor', e.currentTarget.value)}
            />
            <button type="button" class="small" disabled={!prefs.bgColor} onclick={() => prefs.set('bgColor', null)}>
              {t.theme_color}
            </button>
          </div>
        </div>
        <div class="item">
          <div class="text"><div class="name">{t.show_grid}</div></div>
          <Switch label={t.show_grid} checked={prefs.showGrid} onchange={(on) => prefs.set('showGrid', on)} />
        </div>
        <div class="item">
          <div class="text"><div class="name">{t.auto_rotate}</div></div>
          <Switch label={t.auto_rotate} checked={prefs.autoRotate} onchange={(on) => prefs.set('autoRotate', on)} />
        </div>
        <div class="item">
          <div class="text"><div class="name">{t.wireframe}</div></div>
          <Switch label={t.wireframe} checked={prefs.wireframe} onchange={(on) => prefs.set('wireframe', on)} />
        </div>
        <div class="item">
          <div class="text">
            <div class="name">{t.extra_light}</div>
            <div class="hint">{t.extra_light_hint}</div>
          </div>
          <select value={prefs.lightLevel} onchange={(e) => prefs.set('lightLevel', Number(e.currentTarget.value))}>
            {#each LIGHTS as label, i (label)}
              <option value={i}>{t[label + '_short']}</option>
            {/each}
          </select>
        </div>
        <div class="item">
          <div class="text"><div class="name">{t.show_info_start}</div></div>
          <Switch label={t.show_info_start} checked={prefs.showInfo} onchange={(on) => prefs.set('showInfo', on)} />
        </div>
      {:else if section === 'performance'}
        <div class="item">
          <div class="text">
            <div class="name">{t.render_quality}</div>
            <div class="hint">{t.render_quality_hint}</div>
          </div>
          <select value={prefs.quality} onchange={(e) => prefs.set('quality', e.currentTarget.value as Quality)}>
            {#each QUALITIES as [q, label] (q)}
              <option value={q}>{t[label]}</option>
            {/each}
          </select>
        </div>
        <div class="item">
          <div class="text">
            <div class="name">{t.antialias}</div>
            <div class="hint">{t.antialias_hint}</div>
          </div>
          <Switch label={t.antialias} checked={prefs.antialias} onchange={(on) => prefs.set('antialias', on)} />
        </div>
      {:else if section === 'system'}
        <div class="item">
          <div class="text">
            <div class="name">{t.single_window}</div>
            <div class="hint">{t.single_window_hint}</div>
          </div>
          <Switch label={t.single_window} checked={prefs.singleWindow} onchange={(on) => prefs.set('singleWindow', on)} />
        </div>
        <div class="item">
          <div class="text">
            <div class="name">{t.set_default}</div>
            <div class="hint">{t.set_default_hint}</div>
          </div>
          <button type="button" class="small" onclick={onsetdefault}>{t.set_default_button}</button>
        </div>
      {:else if section === 'shortcuts'}
        <div class="item column">
          <dl>
            {#each HOTKEYS as [key, label] (key)}
              <dt><kbd>{key}</kbd></dt>
              <dd>{t[label]}</dd>
            {/each}
          </dl>
        </div>
      {:else}
        <!-- As Farba's About: logo, version, author; the donation line with PayPal on the
             left and Licenses on the right. -->
        <div class="item column about">
          <div class="head">
            <img src={logo} alt="" width="56" height="56" />
            <div>
              <div class="brand">3Dv</div>
              {#if version}<div class="hint">{t.version} {version}</div>{/if}
              <div class="hint">{t.about_text}</div>
              <div class="hint">© 2026 Sergii Sidko</div>
            </div>
          </div>
          <div class="donate">{t.donate_text}</div>
          <div class="about-buttons">
            <!-- The backend opens the fixed PayPal page (open_donate). -->
            <button type="button" class="paypal" onclick={() => void invoke('open_donate').catch(() => {})}>
              <Icon name="heart" size={15} />
              PayPal
            </button>
            <button type="button" class="small with-icon" onclick={onlicenses}>
              <Icon name="license" size={15} />
              {t.licenses}
            </button>
          </div>
        </div>
      {/if}
    </div>
  </div>

  {#snippet buttons()}
    <button type="submit" class="primary">{t.close}</button>
  {/snippet}
</Dialog>

<style>
  .layout {
    display: grid;
    grid-template-columns: 172px 1fr;
    gap: 16px;
    height: 360px;
  }
  nav {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding-right: 12px;
    border-right: 1px solid var(--border-soft);
  }
  nav button {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 32px;
    padding: 0 10px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--fg-dim);
    text-align: left;
    white-space: nowrap;
  }
  nav button:hover {
    background: var(--hover);
    color: var(--fg);
  }
  nav button.on {
    background: var(--accent-soft);
    color: var(--fg);
    font-weight: 600;
  }
  .page {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
    overflow-y: auto;
    padding-right: 4px;
  }
  .item {
    /* Scrolls with the page instead of being squeezed. */
    flex: none;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    min-height: 32px;
    padding: 8px 12px;
    border: 1px solid var(--border-soft);
    border-radius: 8px;
    background: var(--bg-panel);
  }
  .item.column {
    display: block;
  }
  .text {
    min-width: 0;
  }
  .hint {
    margin-top: 2px;
    color: var(--fg-faint);
    font-size: 11.5px;
  }
  .controls {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 6px;
  }
  select {
    flex: none;
    height: 26px;
    padding: 0 6px;
  }
  .segmented {
    display: inline-flex;
    flex: none;
    border: 1px solid var(--border-soft);
    border-radius: 6px;
    overflow: hidden;
  }
  .segmented button {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 26px;
    padding: 0 10px;
    border: 0;
    background: var(--bg-input);
    color: var(--fg-dim);
  }
  .segmented button + button {
    border-left: 1px solid var(--border-soft);
  }
  .segmented button.on {
    background: var(--accent);
    color: var(--accent-fg);
  }
  .small {
    flex: none;
    height: 26px;
    padding: 0 10px;
    border: 1px solid var(--border-soft);
    border-radius: var(--radius);
    background: var(--bg-input);
  }
  .small:hover:not(:disabled) {
    background: var(--hover);
  }
  .small:disabled {
    opacity: 0.5;
  }
  .color {
    width: 34px;
    height: 26px;
    padding: 0 2px;
    background: transparent;
  }
  .paypal {
    display: inline-flex;
    flex: none;
    gap: 6px;
    align-items: center;
    height: 28px;
    padding: 0 12px;
    border: 1px solid var(--accent);
    border-radius: var(--radius);
    background: var(--accent);
    color: var(--accent-fg);
  }
  .paypal:hover {
    filter: brightness(1.1);
  }
  .head {
    display: flex;
    gap: 14px;
    align-items: center;
  }
  .donate {
    margin-top: 12px;
    padding-top: 10px;
    border-top: 1px solid var(--border-soft);
  }
  .about-buttons {
    display: flex;
    justify-content: space-between;
    margin-top: 10px;
  }
  .with-icon {
    display: inline-flex;
    gap: 6px;
    align-items: center;
    height: 28px;
  }
  .about {
    padding: 14px;
  }
  .brand {
    font-size: 20px;
    font-weight: 600;
  }
  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 6px 14px;
    margin: 2px 0;
  }
  dt,
  dd {
    margin: 0;
  }
  dd {
    color: var(--fg-dim);
  }
  kbd {
    display: inline-block;
    min-width: 22px;
    padding: 1px 6px;
    border: 1px solid var(--border-soft);
    border-bottom-width: 2px;
    border-radius: 4px;
    background: var(--bg-input);
    font: 11px/1.5 var(--font);
    text-align: center;
  }
</style>
