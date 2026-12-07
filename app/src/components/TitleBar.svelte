<script lang="ts">
  // The window has no system frame (core/src/main.rs): a transparent drag strip over the
  // top of the viewport with the model's name, the viewer's actions in one frosted pill and
  // the window buttons in another (Hyper's title bar). Double-click on the strip maximises.
  import WindowControls from './WindowControls.svelte';

  let {
    t,
    title,
    infoOn,
    onopen,
    oninfo,
    onsettings,
  }: {
    t: Record<string, string>;
    title: string;
    infoOn: boolean;
    onopen: () => void;
    oninfo: () => void;
    onsettings: () => void;
  } = $props();
</script>

<div class="bar">
  <div class="drag" data-tauri-drag-region>
    <span class="title" data-tauri-drag-region>{title}</span>
  </div>
  <div class="right">
    <div class="pill">
      <button onclick={onopen} aria-label={t.open_file} title="{t.open_file} (Ctrl+O)">
        <svg viewBox="0 0 16 16" aria-hidden="true"
          ><path d="M1.75 4.25v8a1 1 0 0 0 1 1h10.5a1 1 0 0 0 1-1v-6.5a1 1 0 0 0-1-1H8L6.5 3H2.75a1 1 0 0 0-1 1.25z" /></svg
        >
      </button>
      <button class:on={infoOn} onclick={oninfo} aria-label={t.info_toggle} aria-pressed={infoOn} title="{t.info_toggle} (I)">
        <svg viewBox="0 0 16 16" aria-hidden="true"><circle cx="8" cy="8" r="6.25" /><path d="M8 7.25V11.5M8 4.6v.1" /></svg>
      </button>
      <button onclick={onsettings} aria-label={t.settings} title="{t.settings} (O)">
        <svg viewBox="0 0 16 16" aria-hidden="true"
          ><circle cx="8" cy="8" r="2.1" /><path
            d="M8 1.5l1.1 1.6 1.9-.4.5 1.9 1.8.8-.6 1.8 1.3 1.4-1.3 1.4.6 1.8-1.8.8-.5 1.9-1.9-.4L8 14.5l-1.1-1.6-1.9.4-.5-1.9-1.8-.8.6-1.8L2 7.4l1.3-1.4-.6-1.8 1.8-.8.5-1.9 1.9.4z"
          /></svg
        >
      </button>
    </div>
    <WindowControls {t} />
  </div>
</div>

<style>
  .bar {
    position: fixed;
    top: 0;
    left: 0;
    right: 0;
    height: var(--titlebar-h);
    z-index: 40;
    display: flex;
    align-items: flex-start;
    pointer-events: none;
  }
  .drag {
    flex: 1;
    min-width: 0;
    height: 100%;
    display: flex;
    align-items: center;
    padding-left: 14px;
    pointer-events: auto;
  }
  .title {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg-dim);
    font-size: 12px;
    text-shadow: 0 0 6px var(--bg-app);
  }
  .right {
    display: flex;
    gap: 6px;
    padding: 4px 6px 0 0;
    pointer-events: auto;
  }
  .pill {
    display: flex;
    gap: 2px;
    padding: 2px;
    background: var(--bg-glass);
    backdrop-filter: blur(14px) saturate(1.2);
    border: 1px solid color-mix(in srgb, var(--fg) 10%, transparent);
    border-radius: 10px;
    box-shadow: 0 1px 2px rgba(0, 0, 0, 0.12);
  }
  button {
    width: 30px;
    height: 20px;
    display: grid;
    place-items: center;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--fg);
    border-radius: 7px;
    transition:
      background 120ms ease,
      color 120ms ease;
  }
  button:hover {
    background: color-mix(in srgb, var(--accent) 85%, transparent);
    color: var(--accent-fg);
  }
  button.on {
    background: var(--accent-soft);
  }
  svg {
    width: 13px;
    height: 13px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.25;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
</style>
