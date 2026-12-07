<script lang="ts" module>
  // Outline icons on a 16 px grid, stroked in the current colour.
  const PATHS: Record<string, string> = {
    palette:
      'M8 1.75a6.25 6.25 0 1 0 0 12.5c.9 0 1.4-.6 1.4-1.3 0-.9-.7-1.2-.7-2 0-.7.6-1.2 1.3-1.2h1.6a2.6 2.6 0 0 0 2.65-2.6C14.25 4.2 11.5 1.75 8 1.75zM4.75 8.25v.01M5.75 5.25v.01M8.75 4.25v.01M11.25 6v.01',
    cube: 'M8 1.75l5.5 3v6.5L8 14.25l-5.5-3v-6.5zM2.5 4.75L8 7.75l5.5-3M8 7.75v6.5',
    speed: 'M2.25 11.5a5.75 5.75 0 1 1 11.5 0M8 11.5l3-4.25M2.25 11.5h1.5M12.25 11.5h1.5',
    window: 'M2.25 3.25h11.5v9.5H2.25zM2.25 5.75h11.5',
    info: 'M8 1.75a6.25 6.25 0 1 1 0 12.5 6.25 6.25 0 0 1 0-12.5zM8 7.25v4.25M8 4.6v.1',
    auto: 'M8 1.75a6.25 6.25 0 1 1 0 12.5zM8 1.75a6.25 6.25 0 1 0 0 12.5',
    sun: 'M8 5.25a2.75 2.75 0 1 1 0 5.5 2.75 2.75 0 0 1 0-5.5zM8 1.25v1.5M8 13.25v1.5M1.25 8h1.5M13.25 8h1.5M3.2 3.2l1.05 1.05M11.75 11.75l1.05 1.05M3.2 12.8l1.05-1.05M11.75 4.25l1.05-1.05',
    moon: 'M13.5 9.6A5.75 5.75 0 0 1 6.4 2.5a5.75 5.75 0 1 0 7.1 7.1z',
    license: 'M4.25 1.75h5.5l2.5 2.5v10H4.25zM9.75 1.75v2.5h2.5M6.25 7.25h4M6.25 9.5h4M6.25 11.75h2.5',
    keyboard: 'M1.75 4.25h12.5v7.5H1.75zM4.25 6.75v.01M6.75 6.75v.01M9.25 6.75v.01M11.75 6.75v.01M5 9.25h6',
    heart: 'M8 13.5S1.75 9.9 1.75 5.9A3.15 3.15 0 0 1 8 4.6a3.15 3.15 0 0 1 6.25 1.3C14.25 9.9 8 13.5 8 13.5z',
  };

  export type IconName = keyof typeof PATHS;
</script>

<script lang="ts">
  let { name, size = 16 }: { name: string; size?: number } = $props();
</script>

<svg viewBox="0 0 16 16" width={size} height={size} aria-hidden="true"><path d={PATHS[name] ?? ''} /></svg>

<style>
  svg {
    flex: none;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.25;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
</style>
