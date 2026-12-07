<script lang="ts">
  // Modal dialog frame (Farba's): dimmed backdrop, rounded panel with a title, content and a
  // button row. Enter submits, Escape or a click on the backdrop cancels. Focus moves into
  // the dialog when it opens.
  import type { Snippet } from 'svelte';

  let {
    title,
    width = 360,
    onsubmit,
    oncancel,
    children,
    buttons,
  }: {
    title: string;
    width?: number;
    onsubmit: () => void;
    oncancel: () => void;
    children: Snippet;
    buttons: Snippet;
  } = $props();

  let panel: HTMLElement;

  $effect(() => {
    const first = panel.querySelector<HTMLElement>('[data-autofocus], button.primary');
    first?.focus();
    const onKey = (e: KeyboardEvent) => {
      // Stacked dialogs (Settings > Licenses): only the top one (last in the DOM) cancels.
      const open = document.querySelectorAll('[role="dialog"]');
      if (open[open.length - 1] !== panel) return;
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        oncancel();
      }
    };
    window.addEventListener('keydown', onKey, true);
    return () => window.removeEventListener('keydown', onKey, true);
  });
</script>

<div
  class="backdrop"
  role="presentation"
  onpointerdown={(e) => {
    if (e.target === e.currentTarget) oncancel();
  }}
>
  <div class="panel" bind:this={panel} style:width="{width}px" role="dialog" aria-modal="true" aria-label={title}>
    <form
      onsubmit={(e) => {
        e.preventDefault();
        onsubmit();
      }}
    >
      <header>{title}</header>
      <div class="body">{@render children()}</div>
      <footer>{@render buttons()}</footer>
    </form>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 50;
    display: flex;
    align-items: center;
    justify-content: center;
    padding-top: var(--titlebar-h);
    background: var(--backdrop);
  }
  .panel {
    max-width: calc(100vw - 32px);
    max-height: calc(100vh - var(--titlebar-h) - 24px);
    overflow: auto;
    background: var(--bg-popup);
    border: 1px solid var(--border-soft);
    border-radius: 12px;
    box-shadow: var(--shadow);
    animation: pop 0.12s ease-out;
  }
  @keyframes pop {
    from {
      opacity: 0;
      transform: scale(0.97);
    }
  }
  header {
    padding: 14px 18px 4px;
    font-size: 15px;
    font-weight: 600;
  }
  .body {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 8px 18px 12px;
  }
  footer {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding: 10px 18px 16px;
  }
  footer :global(button) {
    min-width: 84px;
    height: 30px;
    padding: 0 14px;
    border: 1px solid var(--border-soft);
    border-radius: var(--radius);
    background: var(--bg-input);
  }
  footer :global(button:hover) {
    background: var(--hover);
  }
  footer :global(button.primary) {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--accent-fg);
  }
  footer :global(button.primary:hover) {
    filter: brightness(1.08);
  }
</style>
