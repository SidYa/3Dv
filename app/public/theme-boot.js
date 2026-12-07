// Applies the saved theme before the first paint (no flash of the wrong theme).
// Plain script (not a module) so it runs synchronously in <head>; kept tiny on purpose.
// lib/theme.svelte.ts owns the same localStorage key (a bare string, not JSON).
(function () {
  var mode = "system";
  try {
    mode = localStorage.getItem("3dv.theme") || "system";
  } catch (e) {}
  var dark =
    mode === "dark" ||
    (mode !== "light" && window.matchMedia("(prefers-color-scheme: dark)").matches);
  document.documentElement.dataset.theme = dark ? "dark" : "light";
})();
