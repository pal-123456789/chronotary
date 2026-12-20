#!/usr/bin/env node
// WHY: the deployed wasm and the CLI must answer the six playground examples with the same JSON.
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

const REQUIRED_NODE_MAJOR = 24;
const DEMO_NOW = "2026-12-18T18:00:00Z";
const DEMO_NOW_MS = 1797616800000;
const CLI_TIMEOUT_MS = 120_000;

// The binding six examples of the playground, with the wasm request the page sends and
// the CLI invocation that produces the same chronotary/<command>/v1 document.
const EXAMPLES = [
  {
    label: "First Monday in cron",
    calls: [
      {
        exportName: "translate",
        request: {
          expr: "0 0 9 ? * MON#1",
          from: "quartz",
          to: "vixie",
          from_runtime: "quartz",
          to_runtime: "cronie",
          now_ms: DEMO_NOW_MS,
        },
        cli: [
          "translate",
          "0 0 9 ? * MON#1",
          "--from",
          "quartz",
          "--to",
          "vixie",
          "--from-runtime",
          "quartz",
          "--to-runtime",
          "cronie",
        ],
        exitCode: 0,
      },
    ],
  },
  {
    label: "First Monday in Kubernetes",
    calls: [
      {
        exportName: "translate",
        request: {
          expr: "0 0 9 ? * MON#1",
          from: "quartz",
          to: "k8s",
          from_runtime: "quartz",
          to_runtime: "k8s",
          now_ms: DEMO_NOW_MS,
        },
        cli: [
          "translate",
          "0 0 9 ? * MON#1",
          "--from",
          "quartz",
          "--to",
          "k8s",
          "--from-runtime",
          "quartz",
          "--to-runtime",
          "k8s",
        ],
        exitCode: 1,
      },
    ],
  },
  {
    label: "Same text, two runtimes",
    calls: [
      {
        exportName: "decide",
        request: {
          op: "eq",
          left: { expr: "0 0 */2 * 1", dialect: "vixie", runtime: "cronie" },
          right: { expr: "0 0 */2 * 1", dialect: "k8s", runtime: "k8s" },
          now_ms: DEMO_NOW_MS,
        },
        cli: [
          "eq",
          "0 0 */2 * 1",
          "0 0 */2 * 1",
          "--left-dialect",
          "vixie",
          "--left-runtime",
          "cronie",
          "--right-dialect",
          "k8s",
          "--right-runtime",
          "k8s",
        ],
        exitCode: 1,
      },
    ],
  },
  {
    label: "New York, November",
    calls: [
      {
        exportName: "decide",
        request: {
          op: "eq",
          left: {
            expr: "0 * * * *",
            dialect: "vixie",
            runtime: "cronie",
            tz: "America/New_York",
          },
          right: {
            expr: "0 0-23 * * *",
            dialect: "vixie",
            runtime: "cronie",
            tz: "America/New_York",
          },
          now_ms: DEMO_NOW_MS,
        },
        cli: [
          "eq",
          "0 * * * *",
          "0 0-23 * * *",
          "--left-dialect",
          "vixie",
          "--left-runtime",
          "cronie",
          "--left-tz",
          "America/New_York",
          "--right-dialect",
          "vixie",
          "--right-runtime",
          "cronie",
          "--right-tz",
          "America/New_York",
        ],
        exitCode: 1,
      },
    ],
  },
  {
    label: "MON-FRI/2",
    calls: [
      {
        exportName: "explain",
        request: {
          expr: "0 0 9 ? * MON-FRI/2",
          dialect: "quartz",
          runtime: "quartz",
          now_ms: DEMO_NOW_MS,
          count: 5,
        },
        cli: [
          "explain",
          "0 0 9 ? * MON-FRI/2",
          "--dialect",
          "quartz",
          "--runtime",
          "quartz",
          "--next",
          "5",
        ],
        exitCode: 2,
      },
      {
        exportName: "explain",
        request: {
          expr: "0 9 * * MON-FRI/2",
          dialect: "k8s",
          runtime: "k8s",
          now_ms: DEMO_NOW_MS,
          count: 5,
        },
        cli: [
          "explain",
          "0 9 * * MON-FRI/2",
          "--dialect",
          "k8s",
          "--runtime",
          "k8s",
          "--next",
          "5",
        ],
        exitCode: 0,
      },
    ],
  },
  {
    label: "The either-day trap",
    calls: [
      {
        exportName: "lint",
        request: {
          expr: "0 9 1-7 * 1",
          dialect: "vixie",
          runtime: "cronie",
          now_ms: DEMO_NOW_MS,
        },
        cli: [
          "lint",
          "0 9 1-7 * 1",
          "--dialect",
          "vixie",
          "--runtime",
          "cronie",
        ],
        exitCode: 1,
      },
    ],
  },
];

function fail(message) {
  console.error("deploy-smoke parity: " + message);
  process.exit(1);
}

function usage() {
  console.error(
    "usage: deploy-smoke-parity.mjs [--base-url URL] [--cli PATH] [--cb TOKEN]",
  );
}

function parse_args(argv) {
  const options = {
    baseUrl: process.env.BASE_URL || "",
    cli: process.env.CLI_BIN || "",
    cb: process.env.RUN_ID || process.env.GITHUB_RUN_ID || "local",
  };
  for (let index = 0; index < argv.length; index += 1) {
    const flag = argv[index];
    const value = argv[index + 1];
    if (flag === "--help" || flag === "-h") {
      usage();
      process.exit(0);
    }
    if (flag === "--base-url" || flag === "--cli" || flag === "--cb") {
      if (!value) {
        fail(`missing value for ${flag}`);
      }
      if (flag === "--base-url") options.baseUrl = value;
      if (flag === "--cli") options.cli = value;
      if (flag === "--cb") options.cb = value;
      index += 1;
      continue;
    }
    fail(`unknown argument ${flag}`);
  }
  if (!options.baseUrl) {
    const owner = process.env.GITHUB_REPOSITORY_OWNER || "";
    if (!owner) {
      fail("--base-url or BASE_URL or GITHUB_REPOSITORY_OWNER is required");
    }
    options.baseUrl = `https://${owner.toLowerCase()}.github.io/chronotary`;
  }
  if (!options.cli) {
    options.cli =
      process.platform === "win32"
        ? "target/release/chronotary.exe"
        : "target/release/chronotary";
  }
  options.baseUrl = options.baseUrl.replace(/\/+$/, "");
  return options;
}

async function fetch_bytes(url) {
  const response = await fetch(url);
  if (!response.ok) {
    fail(`GET ${url} returned HTTP ${response.status}`);
  }
  return new Uint8Array(await response.arrayBuffer());
}

function sha256_hex(bytes) {
  return createHash("sha256").update(bytes).digest("hex");
}

function cli_text(stdout) {
  return stdout.replace(/\r?\n$/, "");
}

function mismatch_detail(wasm, cli) {
  const limit = Math.min(wasm.length, cli.length);
  let at = 0;
  while (at < limit && wasm[at] === cli[at]) at += 1;
  const from = Math.max(0, at - 40);
  const wasm_part = wasm.slice(from, at + 80);
  const cli_part = cli.slice(from, at + 80);
  return `first difference at byte ${at}: wasm=${JSON.stringify(wasm_part)} cli=${JSON.stringify(cli_part)}`;
}

function run_cli(cli, args) {
  const env = { ...process.env };
  delete env.CHRONOTARY_NOW;
  const result = spawnSync(cli, args, {
    encoding: "utf8",
    env,
    timeout: CLI_TIMEOUT_MS,
    maxBuffer: 32 * 1024 * 1024,
  });
  if (result.error) {
    fail(`cannot run ${cli}: ${result.error.message}`);
  }
  return result;
}

async function main() {
  const nodeMajor = Number(process.versions.node.split(".")[0]);
  if (nodeMajor !== REQUIRED_NODE_MAJOR) {
    fail(
      `requires Node.js ${REQUIRED_NODE_MAJOR} (found ${process.version}); run it with Node 24`,
    );
  }
  const options = parse_args(process.argv.slice(2));
  const buildUrl = `${options.baseUrl}/build.json?cb=${encodeURIComponent(options.cb)}`;
  const buildResponse = await fetch(buildUrl);
  if (!buildResponse.ok) {
    fail(`GET ${buildUrl} returned HTTP ${buildResponse.status}`);
  }
  const build = await buildResponse.json();
  if (build.schema !== "chronotary/build/v1") {
    fail(`build.json has unexpected schema ${JSON.stringify(build.schema)}`);
  }
  const assetDir = build.asset_dir;
  if (typeof assetDir !== "string" || !/^b\/[0-9a-f]{16}$/.test(assetDir)) {
    fail(`build.json has an invalid asset_dir ${JSON.stringify(assetDir)}`);
  }
  const glueUrl = `${options.baseUrl}/${assetDir}/chronotary_wasm.js`;
  const wasmUrl = `${options.baseUrl}/${assetDir}/chronotary_wasm_bg.wasm`;
  const glueBytes = await fetch_bytes(glueUrl);
  const wasmBytes = await fetch_bytes(wasmUrl);
  const servedHash = sha256_hex(wasmBytes);
  if (servedHash !== build.wasm_sha256) {
    fail(
      `served wasm sha256 ${servedHash} != build.json wasm_sha256 ${build.wasm_sha256}`,
    );
  }

  const workdir = mkdtempSync(join(tmpdir(), "chronotary-parity-"));
  try {
    const gluePath = join(workdir, "chronotary_wasm.mjs");
    writeFileSync(gluePath, glueBytes);
    const module = await import(pathToFileURL(gluePath).href);
    if (typeof module.initSync !== "function") {
      fail("the deployed glue has no initSync export");
    }
    module.initSync({ module: wasmBytes });

    const version = JSON.parse(module.version());
    if (version.chronotary !== build.chronotary) {
      fail(
        `wasm version chronotary ${version.chronotary} != build.json ${build.chronotary}`,
      );
    }
    if (version.tzdata !== build.tzdata) {
      fail(`wasm version tzdata ${version.tzdata} != build.json ${build.tzdata}`);
    }

    let calls = 0;
    for (const example of EXAMPLES) {
      for (const call of example.calls) {
        const exportFn = module[call.exportName];
        if (typeof exportFn !== "function") {
          fail(`the deployed wasm has no ${call.exportName} export`);
        }
        const wasm = exportFn(JSON.stringify(call.request));
        if (typeof wasm !== "string") {
          fail(`${example.label}: ${call.exportName} did not return a string`);
        }
        const args = [
          ...call.cli,
          "--no-config",
          "--now",
          DEMO_NOW,
          "--format",
          "json",
        ];
        const result = run_cli(options.cli, args);
        if (result.status !== call.exitCode) {
          fail(
            `${example.label}: CLI exited ${result.status}, expected ${call.exitCode}; stderr: ${result.stderr.trim()}`,
          );
        }
        const cli = cli_text(result.stdout);
        if (wasm !== cli) {
          fail(
            `${example.label}: wasm ${call.exportName} JSON differs from the CLI JSON; ${mismatch_detail(wasm, cli)}`,
          );
        }
        calls += 1;
      }
    }
    console.log(
      `deploy-smoke parity: OK (${EXAMPLES.length} demo examples, ${calls} wasm calls match the CLI JSON byte for byte; commit ${build.commit})`,
    );
  } finally {
    rmSync(workdir, { recursive: true, force: true });
  }
}

main().catch((error) => fail(error && error.stack ? error.stack : String(error)));
