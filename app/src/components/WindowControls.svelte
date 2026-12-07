<script lang="ts">
  // Minimise / maximise / close for the custom title bar, in a floating frosted pill (as in
  // Hyper). Drawn in the theme: accent on hover, the Windows close red for close.
  import { getCurrentWindow } from '@tauri-apps/api/window';

  let { t }: { t: Record<string, string> } = $props();

  const win = getCurrentWindow();
  let maximized = $state(false);

  $effect(() => {
    let off: (() => void) | undefined;
    let gone = false;
    const sync = () =>
      win
        .isMaximized()
        .then((m) => (maximized = m))
        .catch(() => {});
    void sync();
    win
      .onResized(sync)
      .then((u) => {
        // unmounted before the listener was registered: drop it at once
        if (gone) u();
        else off = u;
      })
      .catch(() => {});
    return () => {
      gone = true;
      off?.();
    };
  });
</script>

<div class="pill">
  <button onclick={() => win.minimize()} aria-label={t.window_minimize} title={t.window_minimize}>
    <svg viewBox="0 0 12 12" aria-hidden="true"><path d="M1.5 6h9" /></svg>
  </button>
  <button
    onclick={() => win.toggleMaximize()}
    aria-label={maximized ? t.window_restore : t.window_maximize}
    title={maximized ? t.window_restore : t.window_maximize}
  >
    {#if maximized}
      <svg viewBox="0 0 12 12" aria-hidden="true"><path d="M3.5 3.5V1.5h7v7h-2M1.5 3.5h7v7h-7z" /></svg>
    {:else}
      <svg viewBox="0 0 12 12" aria-hidden="true"><path d="M1.5 1.5h9v9h-9z" /></svg>
    {/if}
  </button>
  <button class="close" onclick={() => win.close()} aria-label={t.window_close} title={t.window_close}>
    <svg viewBox="0 0 12 12" aria-hidden="true"><path d="M2 2l8 8M10 2l-8 8" /></svg>
  </button>
</div>

<style>
  .pill {
    display: flex;
    gap: 2px;
    padding: 2px;
    /* own frosted backing: the model is drawn under the buttons */
    background: var(--bg-glass);
    backdrop-filter: blur(14px) saturate(1.2);
    border: 1px solid color-mix(in srgb, var(--fg) 10%, transparent);
    border-radius: 10px;
    box-shadow: 0 1px 2px rgba(0, 0, 0, 0.12);
  }
  button {
    width: 34px;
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
  button:active {
    background: var(--accent);
  }
  .close:hover,
  .close:active {
    background: var(--close-hover);
    color: #fff;
  }
  svg {
    width: 11px;
    height: 11px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
</style>
