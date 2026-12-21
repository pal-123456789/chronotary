#!/usr/bin/env node
// WHY (OD-10.T8): the hardened book must render under the binding CSP with zero
// securitypolicyviolation events and a populated sidebar.
import { spawn } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import net from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";

function fail(message) {
  console.error("deploy-smoke book: " + message);
  process.exit(1);
}

function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

function find_free_port() {
  return new Promise((resolve, reject) => {
    const server = net.createServer();
    server.on("error", reject);
    server.listen(0, "127.0.0.1", () => {
      const address = server.address();
      const port = typeof address === "object" && address ? address.port : 0;
      server.close(() => resolve(port));
    });
  });
}

async function wait_for_websocket(port) {
  const deadline = Date.now() + 20_000;
  while (Date.now() < deadline) {
    try {
      const response = await fetch(`http://127.0.0.1:${port}/json/version`);
      if (response.ok) {
        const version = await response.json();
        if (version.webSocketDebuggerUrl) {
          return version.webSocketDebuggerUrl;
        }
      }
    } catch {
      // Chrome is still starting.
    }
    await sleep(100);
  }
  fail("Chrome did not open its DevTools endpoint");
}

class Cdp {
  constructor(ws) {
    this.ws = ws;
    this.next_id = 1;
    this.pending = new Map();
    this.listeners = new Map();
    ws.addEventListener("message", (event) => {
      const raw =
        typeof event.data === "string"
          ? event.data
          : Buffer.from(event.data).toString("utf8");
      const message = JSON.parse(raw);
      if (message.id !== undefined) {
        const pending = this.pending.get(message.id);
        if (!pending) {
          return;
        }
        this.pending.delete(message.id);
        if (message.error) {
          pending.reject(new Error(message.error.message || JSON.stringify(message.error)));
        } else {
          pending.resolve(message.result || {});
        }
        return;
      }
      for (const listener of this.listeners.get(message.method) || []) {
        listener(message.params || {}, message.sessionId);
      }
    });
  }

  send(method, params = {}, session_id = undefined) {
    const id = this.next_id;
    this.next_id += 1;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      const request = { id, method, params };
      if (session_id) {
        request.sessionId = session_id;
      }
      this.ws.send(JSON.stringify(request));
    });
  }

  on(method, listener) {
    const list = this.listeners.get(method) || [];
    list.push(listener);
    this.listeners.set(method, list);
  }
}

async function main() {
  const url = process.argv[2] || process.env.BOOK_URL || "";
  if (!url) {
    fail("usage: deploy-smoke-book.mjs <book index URL>");
  }
  const chrome = process.env.CHROME_BIN || "";
  if (!chrome) {
    fail("CHROME_BIN is not set");
  }
  const profile = mkdtempSync(join(tmpdir(), "chronotary-book-chrome-"));
  const port = await find_free_port();
  const child = spawn(
    chrome,
    [
      "--headless=new",
      "--no-sandbox",
      "--disable-gpu",
      "--disable-dev-shm-usage",
      "--no-first-run",
      "--no-default-browser-check",
      `--remote-debugging-port=${port}`,
      `--user-data-dir=${profile}`,
      "about:blank",
    ],
    { stdio: "ignore" },
  );
  let ws = null;
  try {
    const websocket_url = await wait_for_websocket(port);
    ws = new WebSocket(websocket_url);
    await new Promise((resolve, reject) => {
      ws.addEventListener("open", resolve);
      ws.addEventListener("error", () => reject(new Error("Chrome websocket failed")));
    });
    const cdp = new Cdp(ws);
    const { targetId } = await cdp.send("Target.createTarget", { url: "about:blank" });
    const { sessionId } = await cdp.send("Target.attachToTarget", {
      targetId,
      flatten: true,
    });
    await cdp.send("Page.enable", {}, sessionId);
    await cdp.send("Runtime.enable", {}, sessionId);
    await cdp.send(
      "Page.addScriptToEvaluateOnNewDocument",
      {
        source: `window.__chronotaryCspViolations = [];
          document.addEventListener("securitypolicyviolation", function (event) {
            window.__chronotaryCspViolations.push({
              directive: event.violatedDirective,
              blocked: event.blockedURI,
              disposition: event.disposition
            });
          });`,
      },
      sessionId,
    );
    const loaded = new Promise((resolve, reject) => {
      const timer = setTimeout(
        () => reject(new Error("book page load timed out")),
        30_000,
      );
      cdp.on("Page.loadEventFired", (_params, event_session) => {
        if (event_session === sessionId) {
          clearTimeout(timer);
          resolve();
        }
      });
    });
    await cdp.send("Page.navigate", { url }, sessionId);
    await loaded;
    await sleep(500);
    const evaluated = await cdp.send(
      "Runtime.evaluate",
      {
        expression: `(() => {
          const violations = window.__chronotaryCspViolations || [];
          const sidebar = document.getElementById("mdbook-sidebar");
          const links = sidebar ? sidebar.querySelectorAll("a").length : 0;
          return JSON.stringify({ violations, sidebar: !!sidebar, links });
        })()`,
        returnByValue: true,
      },
      sessionId,
    );
    const value = JSON.parse(evaluated.result.value);
    if (!Array.isArray(value.violations) || value.violations.length !== 0) {
      fail(
        "CSP violations on book/index.html: " + JSON.stringify(value.violations || []),
      );
    }
    if (!value.sidebar) {
      fail("book/index.html has no #mdbook-sidebar element");
    }
    if (!(value.links > 0)) {
      fail("book/index.html sidebar has no chapter links (toc.js did not run)");
    }
    console.log(
      `deploy-smoke book: OK (0 CSP violations, sidebar with ${value.links} links)`,
    );
  } finally {
    if (ws) {
      try {
        ws.close();
      } catch {
        // closing an already-closed socket is harmless
      }
    }
    child.kill();
    await sleep(200);
    rmSync(profile, { recursive: true, force: true });
  }
}

main().catch((error) => fail(error && error.message ? error.message : String(error)));
