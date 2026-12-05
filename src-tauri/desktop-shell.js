(() => {
  document.addEventListener("contextmenu", event => {
    if (event.target instanceof Element && event.target.closest('input:not([type="range"]), textarea, [contenteditable="true"]')) return;
    event.preventDefault();
  }, true);
  const api = window.__TAURI__?.window;
  if (!api) { console.error("Desktop window API unavailable"); return; }
  const win = api.getCurrentWindow();
  const bar = document.getElementById("lb-desktop-titlebar");
  const maxButton = bar.querySelector('[data-window-action="maximize"]');
  async function syncMax() {
    try {
      const maximized = await win.isMaximized();
      maxButton.setAttribute("aria-label", maximized ? "Restore" : "Maximize");
      maxButton.title = maximized ? "Restore" : "Maximize";
      maxButton.querySelector("svg").innerHTML = maximized
        ? '<path d="M6 3h7v7M3 6h7v7H3z"/>'
        : '<rect x="3" y="3" width="10" height="10" rx=".5"/>';
    } catch (error) { console.error(error); }
  }
  bar.addEventListener("click", async (event) => {
    const button = event.target.closest("[data-window-action]");
    if (!button) return;
    try {
      switch (button.dataset.windowAction) {
        case "minimize": await win.minimize(); break;
        case "maximize": await win.toggleMaximize(); await syncMax(); break;
        case "close": await win.close(); break;
      }
    } catch (error) { console.error("Window control failed:", error); }
  });
  window.addEventListener("resize", syncMax);
  syncMax();
})();
