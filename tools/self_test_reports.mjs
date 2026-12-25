#!/usr/bin/env node
// Reads the release test reports that DocFlow sent (ADR 0068).
//
//   node tools/self_test_reports.mjs [version]
//
// Exit 0: the newest report of that version passed. 1: it has a failed check.
// 2: the reports could not be read. 3: that version was not tested yet.

import { readFileSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");

/** The public client address and key, from the one place that defines them. */
export function endpoint(source) {
  const read = (name) =>
    source.match(new RegExp(`const ${name}: &str = "([^"]+)"`, "u"))?.[1];
  const url = read("SUPABASE_URL");
  const key = read("SUPABASE_KEY");
  if (!url || !key) throw new Error("the client address was not found in native.rs");
  return { url, key };
}

/** Newest first, one entry per run. A damaged row is reported, not hidden. */
export function parseReports(rows) {
  const seen = new Set();
  return rows
    .filter(({ run_id: runId }) => !seen.has(runId) && seen.add(runId))
    .map(({ created_at: receivedAt, run_id: runId, report }) => {
      try {
        const value = JSON.parse(report);
        if (typeof value.version !== "string" || !Array.isArray(value.checks)) throw new Error();
        return {
          receivedAt,
          runId,
          version: value.version,
          platform: `${value.os}-${value.arch}`,
          checks: value.checks.map(([id, status, millis, detail]) => ({ id, status, millis, detail })),
        };
      } catch {
        return { receivedAt, runId, version: "unreadable", platform: "", checks: [] };
      }
    });
}

export function verdict(reports, version) {
  const latest = reports.find((report) => report.version === version);
  if (!latest) return 3;
  return latest.checks.length === 0 || latest.checks.some(({ status }) => status === "failed") ? 1 : 0;
}

export function format({ receivedAt, version, platform, checks }) {
  return [
    `${version} ${platform} ${receivedAt}`,
    ...checks.map(({ id, status, millis, detail }) => `  ${status.padEnd(7)} ${id} ${millis}ms ${detail}`),
  ].join("\n");
}

async function main() {
  const version = process.argv[2] ?? readFileSync(join(root, "VERSION"), "utf8").trim();
  const readKey =
    process.env.DOCFLOW_SELF_TEST_KEY ??
    readFileSync(join(homedir(), ".config/docflow/self-test-read-key"), "utf8");
  const { url, key } = endpoint(readFileSync(join(root, "src-tauri/src/native.rs"), "utf8"));
  const response = await fetch(`${url}/rest/v1/rpc/self_test_reports`, {
    method: "POST",
    headers: { apikey: key, "Content-Type": "application/json" },
    body: JSON.stringify({ p_key: readKey.trim(), p_limit: 50 }),
  });
  if (!response.ok) throw new Error(`the report service answered ${response.status}`);
  const reports = parseReports(await response.json());
  const matching = reports.filter((report) => report.version === version);
  console.log(
    matching.length
      ? matching.map(format).join("\n")
      : `No report for ${version}. Versions seen: ${[...new Set(reports.map((report) => report.version))].join(", ") || "none"}`,
  );
  return verdict(reports, version);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main().then(
    (code) => {
      process.exitCode = code;
    },
    (error) => {
      console.error(`Release test reports could not be read: ${error.message}`);
      process.exitCode = 2;
    },
  );
}
