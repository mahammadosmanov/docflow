import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import test from "node:test";

import { endpoint, format, parseReports, verdict } from "./self_test_reports.mjs";

const row = (runId, version, checks) => ({
  created_at: "2026-12-25T00:00:00Z",
  run_id: runId,
  report: JSON.stringify({ schema: 1, version, os: "windows", arch: "x86_64", checks }),
});

test("the newest report decides and a repeated upload counts once", () => {
  const reports = parseReports([
    row("b", "2.17.0", [["excel", "passed", 9, "workbooks=2"]]),
    row("b", "2.17.0", [["excel", "passed", 9, "workbooks=2"]]),
    row("a", "2.17.0", [["excel", "failed", 9, "error.print.excelComFailed"]]),
  ]);
  assert.equal(reports.length, 2);
  assert.equal(verdict(reports, "2.17.0"), 0);
  assert.equal(verdict(reports.slice(1), "2.17.0"), 1);
  assert.equal(verdict(reports, "2.18.0"), 3);
  assert.match(format(reports[1]), /failed {2}excel 9ms error\.print\.excelComFailed/u);
});

test("a damaged or empty report never counts as passed", () => {
  const reports = parseReports([
    { created_at: "", run_id: "x", report: "{" },
    row("y", "2.17.0", []),
  ]);
  assert.equal(reports[0].version, "unreadable");
  assert.equal(verdict(reports, "2.17.0"), 1);
});

test("the address comes from the client and no read key is in the repository", () => {
  const { url, key } = endpoint(readFileSync("src-tauri/src/native.rs", "utf8"));
  assert.match(url, /^https:\/\/[a-z]+\.supabase\.co$/u);
  assert.match(key, /^sb_publishable_/u);
  const sql = readFileSync("docs/supabase_self_tests.sql", "utf8");
  const [hash] = sql.match(/'[0-9a-f]{64}'/u) ?? [];
  assert.ok(hash, "the function stores a SHA-256");
  assert.notEqual(hash, `'${createHash("sha256").update("").digest("hex")}'`);
  assert.doesNotMatch(sql.replace(/^--.*$/gmu, ""), /user_email|user_id|device|service_role/u);
});
