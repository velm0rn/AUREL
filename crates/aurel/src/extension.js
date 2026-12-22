// Runs in an extension's pop-up before its own code. AUREL replaces "PAGE" with the address of the page the user is on.
(() => {
  const page = "PAGE";
  const tabs = globalThis.chrome?.tabs;
  if (!tabs?.query || !page) return;
  const real = tabs.query.bind(tabs);
  const query = async (info) => {
    if (!info?.active) return real(info);
    const { currentWindow, lastFocusedWindow, windowId, ...rest } = info;
    const found = (await real(rest)).filter((tab) => tab.url === page || tab.pendingUrl === page);
    // Without the "tabs" permission addresses are missing. The most recently used page is then the best guess.
    if (found.length) return found.slice(0, 1);
    const others = (await real(rest)).filter((tab) => tab.url !== location.href);
    return others.sort((a, b) => (b.lastAccessed ?? 0) - (a.lastAccessed ?? 0)).slice(0, 1);
  };
  tabs.query = (info, done) => {
    const result = query(info);
    if (!done) return result;
    result.then(done);
  };
})();
