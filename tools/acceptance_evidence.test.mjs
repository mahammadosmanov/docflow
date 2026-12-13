import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { checksum } from "./checksum.mjs";

const cli = fileURLToPath(new URL("./acceptance_evidence.mjs", import.meta.url));
const version = readFileSync(new URL("../VERSION", import.meta.url), "utf8").trim();
const ledger = readFileSync(new URL("../docs/ACCEPTANCE.md", import.meta.url), "utf8");
const gates = [[1, 14], [13, 18], [16, 10], [19, 13], [4, 10]];

// Temporary synthetic inputs only. No Windows run or installer is required.
function fixture(t) {
  const dir = mkdtempSync(join(tmpdir(), "acceptance-private-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const installer = join(dir, "fixture.exe");
  writeFileSync(installer, "test bytes only");
  const hash = checksum(installer);
  const rows = {};
  for (const [ledgerRow, count] of gates) {
    rows[ledgerRow] = {
      schemaVersion: 1, ledgerRow,
      gate: ledger.split("\n").find(line => line.startsWith(`| ${ledgerRow} |`)).split("|")[2].trim(),
      status: "Passed", nativeWindowsHost: true, candidateVersion: version,
      installerSha256: hash, date: "2026-01-01", windowsVersion: "Windows 11 Pro build 26100",
      applications: {
        excel: ledgerRow === 13 ? "Excel 16.0" : "n/a",
        outlook: ledgerRow === 16 ? "Outlook 16.0" : "n/a",
        printers: ledgerRow === 19 ? [
          { model: "Microsoft Print to PDF", driver: "PDF driver 1" },
          { model: "Test physical printer", driver: "Test driver 2" },
        ] : [],
      },
      stepResults: Array.from({ length: count }, (_, i) => ({
        step: `${ledgerRow}.${i + 1}`, result: "pass", observed: "Synthetic test only",
      })),
      failures: [], note: "",
    };
  }
  function run() {
    for (const [id, row] of Object.entries(rows)) {
      writeFileSync(join(dir, `row-${id}.json`), JSON.stringify(row));
    }
    return spawnSync(process.execPath, [cli, installer, hash, dir], { encoding: "utf8" });
  }
  return { rows, run, installer, dir };
}

test("only a complete candidate-bound set reaches manual review", t => {
  const { run, rows, installer } = fixture(t);
  const result = run();
  assert.equal(result.status, 0, result.stderr);
  assert.match(result.stdout, /manual review required/i);
  rows[4].candidateVersion = "0.0.0";
  assert.equal(run().status, 1);
  rows[4].candidateVersion = version;
  rows[4].installerSha256 = "a".repeat(64);
  assert.equal(run().status, 1);
  rows[4].installerSha256 = rows[1].installerSha256;
  writeFileSync(installer, "changed");
  assert.equal(run().status, 1);
});
test("rejects missing, duplicate, extra and mislabelled records", t => {
  const { rows, run, dir } = fixture(t);
  delete rows[1];
  assert.equal(run().status, 1);
  rows[1] = rows[4];
  assert.equal(run().status, 1);
  rows[1] = fixture(t).rows[1];
  writeFileSync(join(dir, "copy.json"), JSON.stringify(rows[1]));
  assert.equal(run().status, 1);
});

for (const [label, mutate] of [
  ["missing step", row => row.stepResults.pop()],
  ["duplicate step", row => row.stepResults[0] = row.stepResults[1]],
  ["foreign step", row => row.stepResults[0].step = "4.1"],
  ["wrong gate", row => row.gate = "other"],
  ["non-native", row => row.nativeWindowsHost = "true"],
  ["schema mismatch", row => row.schemaVersion = 2],
  ["invalid date", row => row.date = "2026-02-29"],
  ["future date", row => row.date = "9999-12-31"],
  ["credential", row => row.note = "Bearer private"],
  ["network address", row => row.note = "192.168.1.1"],
  ["no Windows build", row => row.windowsVersion = "n/a"],
  ["missing Excel", row => row.applications.excel = "n/a"],
  ["missing Outlook", (_, rows) => rows[16].applications.outlook = ""],
  ["duplicate printer", (_, rows) => rows[19].applications.printers.fill(rows[19].applications.printers[0])],
  ["no PDF printer", (_, rows) => rows[19].applications.printers[0].model = "Other"],
  ["empty observation", row => row.stepResults[0].observed = " "],
  ["template placeholder", row => row.note = "<free text>"],
  ["unexpected field", row => row.stepResults[0].subject = "private"],
  ["path", row => row.note = "C:\\private\\data"],
  ["document", row => row.stepResults[0].observed = "private.xlsx"],
  ["address", row => row.applications.excel = "private@example.test"],
]) {
  test(`rejects ${label} without echoing input`, t => {
    const { rows, run } = fixture(t);
    mutate(rows[13], rows);
    const result = run();
    assert.equal(result.status, 1);
    assert.doesNotMatch(result.stdout + result.stderr, /private/i);
  });
}
test("only 13.18 can skip with the documented OneDrive reason", t => {
  const { rows, run } = fixture(t);
  const row = rows[13];
  row.stepResults.at(-1).result = "skipped";
  assert.equal(run().status, 1);
  row.note = "OneDrive was slow.";
  assert.equal(run().status, 1);
  row.note = "OneDrive not used for daily workbook work.";
  assert.equal(run().status, 0);
  row.stepResults[0].result = "skipped";
  assert.equal(run().status, 1);
});

test("failed steps need exactly one matching summary and cannot pass", t => {
  const { rows, run } = fixture(t);
  const row = rows[16];
  row.stepResults[2].result = "fail";
  assert.equal(run().status, 1);
  row.status = "Failed";
  assert.equal(run().status, 1);
  row.failures.push({ step: "16.3", summary: "Synthetic mismatch" });
  assert.equal(run().status, 2);
  row.failures.push(row.failures[0]);
  assert.equal(run().status, 1);
  row.failures.pop();
  row.failures[0].summary = "private.msg";
  assert.equal(run().status, 1);
});

test("row 19 accepts only the PDF printer when a failure stops testing before physical printing", t => {
  const { rows, run } = fixture(t);
  const row = rows[19];
  row.applications.printers.pop();
  assert.equal(run().status, 1); // Passed still requires both printers.
  row.status = "Failed";
  row.stepResults[4].result = "fail";
  row.failures.push({ step: "19.5", summary: "Duplicate output made further printing unsafe" });
  for (const item of row.stepResults.slice(5)) item.result = "not-run";
  const result = run();
  assert.equal(result.status, 2, result.stderr);
  row.stepResults[6].result = "pass";
  assert.equal(run().status, 1); // Step 19.7 used the physical printer.
});

test("blocked records still need all steps and a reason", t => {
  const { rows, run } = fixture(t);
  const row = rows[19];
  for (const item of row.stepResults) item.result = "not-run";
  assert.equal(run().status, 1);
  row.status = "Blocked";
  assert.equal(run().status, 1);
  row.applications.printers = [];
  row.note = "Printer unavailable";
  assert.equal(run().status, 2);
  row.stepResults.pop();
  assert.equal(run().status, 1);
});

test("duplicate JSON keys and syntax errors never expose raw evidence", t => {
  const { rows, run, dir } = fixture(t);
  const original = JSON.stringify(rows[1]);
  delete rows[1];
  for (const raw of [original.replace('{', '{"no\\u0074e":"private",'), '{"private":']) {
    writeFileSync(join(dir, "row-1.json"), raw);
    const result = run();
    assert.equal(result.status, 1);
    assert.doesNotMatch(result.stderr + result.stdout, /private/);
  }
});
