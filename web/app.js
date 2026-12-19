// WHY: JSON strings in and out, so the browser and the CLI share one serde layer and one set of schemas.
import init, { version } from "./chronotary_wasm.js";

async function start() {
  const status = document.getElementById("status");
  try {
    await init();
    const wasm = JSON.parse(version());
    const response = await fetch("build.json?t=" + Date.now(), {
      cache: "no-store",
    });
    if (!response.ok) throw new Error("build.json");
    const build = await response.json();
    const footer = document.getElementById("footer");
    if (footer) {
      footer.textContent = `Chronotary ${build.chronotary} (tzdata ${build.tzdata}; commit ${build.commit}; wasm ${wasm.schema})`;
    }
    document.body.dataset.ready = "1";
    if (status) status.textContent = "Ready";
  } catch (_error) {
    if (status) {
      status.textContent =
        "This browser cannot run the playground; use the release binaries";
    }
  }
}

start();
