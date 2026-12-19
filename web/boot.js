// WHY: the page shell is stable and hash-free; boot.js reads build.json and loads the hashed assets.
(function () {
  "use strict";

  const GUARD = "This page was updated while open; reload";
  const BROWSER =
    "This browser cannot run the playground; use the release binaries";

  function statusNode() {
    return document.getElementById("status");
  }

  function showStale() {
    const node = statusNode();
    if (node) node.textContent = GUARD;
  }

  function showBrowser() {
    const node = statusNode();
    if (!node) return;
    node.textContent = BROWSER + " ";
    const link = document.createElement("a");
    link.href = "./README.md";
    link.textContent = "README";
    node.appendChild(link);
  }

  function wasmAllowed() {
    if (typeof WebAssembly === "undefined") return false;
    try {
      const probe = new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0]);
      new WebAssembly.Module(probe);
      return true;
    } catch (_error) {
      return false;
    }
  }

  function pageScript() {
    return location.pathname.endsWith("verify.html") ? "verify.js" : "app.js";
  }

  function injectStylesheet(url) {
    const link = document.createElement("link");
    link.rel = "stylesheet";
    link.href = url;
    link.onerror = showStale;
    document.head.appendChild(link);
  }

  function injectModule(url) {
    const script = document.createElement("script");
    script.type = "module";
    script.src = url;
    script.onerror = showStale;
    document.head.appendChild(script);
  }

  async function start() {
    if (!wasmAllowed()) {
      showBrowser();
      return;
    }
    let build;
    try {
      const response = await fetch("build.json?t=" + Date.now(), {
        cache: "no-store",
      });
      if (!response.ok) throw new Error("build.json");
      build = await response.json();
    } catch (_error) {
      showStale();
      return;
    }
    if (
      !build ||
      typeof build.asset_dir !== "string" ||
      build.asset_dir.length === 0
    ) {
      showStale();
      return;
    }
    const base = "./" + build.asset_dir.replace(/\/+$/, "") + "/";
    injectStylesheet(base + "style.css");
    injectModule(base + pageScript());
  }

  start();
})();
