import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { checksum } from "./checksum.mjs";

const gates = new Map([[1, 14], [13, 18], [16, 10], [19, 13], [4, 10]]);
const version = readFileSync(new URL("../VERSION", import.meta.url), "utf8").trim();
const ledger = readFileSync(new URL("../docs/ACCEPTANCE.md", import.meta.url), "utf8");

function fields(value, names) {
  return value && typeof value === "object" && !Array.isArray(value) &&
    Object.keys(value).length === names.length && names.every(name => Object.hasOwn(value, name));
}

// Reject common disclosures, not a substitute for reading the text before sharing.
function text(value) {
  return typeof value === "string" && value.length <= 500 && value.trim() !== "" &&
    !/^(?:n\/?a|none|unknown|tbd|todo|pending|[-.]+)$/i.test(value.trim()) &&
    !/\b(?:bearer\s|(?:password|token|secret|api[_ -]?key)\s*[:=])|\b(?:\d{1,3}\.){3}\d{1,3}\b/i.test(value) &&
    !/[<>@/\\\p{Cc}\p{Cf}]|\.(?:pdf|docx?|xlsx?|xlsm|msg|eml|csv|txt|png|jpe?g|zip)\b|\b(?:subject|from|to|cc|bcc):|\bRFI-[A-Z]{3}-\d{4}\b/iu.test(value);
}

function validApps(apps, id, status, stepResults) {
  const blocked = status === "Blocked";
  if (!fields(apps, ["excel", "outlook", "printers"]) || !Array.isArray(apps.printers)) return false;
  for (const [name, row] of [["excel", 13], ["outlook", 16]]) {
    if (apps[name] === "n/a" && (id !== row || blocked)) continue;
    if (!text(apps[name]) || !/\d/.test(apps[name])) return false;
  }
  const models = new Set();
  for (const printer of apps.printers) {
    if (!fields(printer, ["model", "driver"])) return false;
    if (apps.printers.length === 1 && printer.model === "n/a" && printer.driver === "n/a") break;
    if (!text(printer.model) || !text(printer.driver)) return false;
    const model = printer.model.trim().replace(/\s+/g, " ").toLowerCase();
    if (models.has(model)) return false;
    models.add(model);
  }
  if (id !== 19 || blocked) return true;
  if (!models.has("microsoft print to pdf")) return false;
  // Gate 19 first uses the physical or network printer at step 19.7.
  return models.size >= 2 || (status === "Failed" && stepResults.every(
    item => Number(item.step.split(".")[1]) < 7 || item.result === "not-run"));
}

function validate(record, id, count) {
  const gate = ledger.split("\n").find(line => line.startsWith(`| ${id} |`))?.split("|")[2].trim();
  if (!fields(record, ["schemaVersion", "ledgerRow", "gate", "status", "nativeWindowsHost",
    "candidateVersion", "installerSha256", "date", "windowsVersion", "applications",
    "stepResults", "failures", "note"]) || record.schemaVersion !== 1 || record.gate !== gate ||
    record.nativeWindowsHost !== true) return "schema, gate or native host";
  const { date, windowsVersion, stepResults, note } = record;
  // The Windows host may be as far ahead as UTC+14.
  if (typeof date !== "string" || !/^\d{4}-\d{2}-\d{2}$/.test(date) ||
      Date.parse(date) > Date.now() + 14 * 3600000 || !Number.isFinite(Date.parse(date)) || new Date(date).toISOString().slice(0, 10) !== date) return "date";

  if (note !== "" && !text(note)) return "note";
  if (!Array.isArray(stepResults) || stepResults.length !== count) return "step count";
  const expected = new Set(Array.from({ length: count }, (_, i) => `${id}.${i + 1}`));
  const failed = new Set();
  let notRun = false;
  for (const item of stepResults) {
    if (!fields(item, ["step", "result", "observed"]) || !expected.delete(item.step) ||
        !text(item.observed)) return "step ID or observation";
    switch (item.result) {
      case "pass": break;
      case "fail": failed.add(item.step); break;
      case "not-run": notRun = true; break;
      case "skipped":
        if (item.step !== "13.18" || !/\bOneDrive (?:is )?not used\b/i.test(note)) return "skip and OneDrive reason";
        break;
      default: return "step result";
    }
  }
  const status = failed.size ? "Failed" : notRun ? "Blocked" : "Passed";
  if (record.status !== status || (status === "Blocked" && !note)) return "status or blocker";
  if (!text(windowsVersion) || !/\bWindows\b.*\d{4}/i.test(windowsVersion) ||
      !validApps(record.applications, id, status, stepResults)) return "Windows or application details";
  if (!Array.isArray(record.failures)) return "failures";
  for (const failure of record.failures) {
    if (!fields(failure, ["step", "summary"]) || !failed.delete(failure.step) ||
        !text(failure.summary)) return "failure step or summary";
  }
  if (failed.size) return "missing failure summary";
}

function readRecord(path) {
  const raw = readFileSync(path, "utf8").replace(/^\uFEFF/, "");
  const record = JSON.parse(raw);
  // JSON.parse silently drops earlier duplicate keys, including escaped spellings.
  // Every colon outside a quoted string denotes one property in valid JSON.
  const properties = json => json.replace(/"(?:[^"\\]|\\.)*"/g, "").split(":").length;
  if (properties(raw) !== properties(JSON.stringify(record))) throw new Error("Duplicate key");
  return record;
}

function main(args) {
  if (args.length !== 3) {
    console.error("Usage: node tools/acceptance_evidence.mjs <installer.exe> <verified-sha256> <evidence-directory>");
    return 1;
  }
  const [installer, hash, dir] = args;
  if (!/^[a-f0-9]{64}$/.test(hash) || checksum(installer) !== hash) {
    console.error("Installer checksum mismatch.");
    return 1;
  }
  const files = readdirSync(dir).filter(name => /\.json$/i.test(name) && name !== "smoke.json");
  if (files.length !== gates.size || ![...gates.keys()].every(id => files.includes(`row-${id}.json`))) {
    console.error("Expected exactly one row file for each kit gate.");
    return 1;
  }
  let hasIssues = false;
  for (const [id, count] of gates) {
    const record = readRecord(join(dir, `row-${id}.json`));
    if (record.ledgerRow !== id || record.candidateVersion !== version || record.installerSha256 !== hash) {
      console.error(`Row ${id}: candidate mismatch.`);
      return 1;
    }
    const error = validate(record, id, count);
    if (error) {
      console.error(`Row ${id}: check ${error}.`);
      return 1;
    }
    if (record.status !== "Passed") {
      console.error(`Row ${id}: reported ${record.status}.`);
      hasIssues = true;
    }
  }
  console.log("Evidence structure checked; manual review required. No ledger changes.");
  return hasIssues ? 2 : 0;
}

try {
  process.exitCode = main(process.argv.slice(2));
} catch {
  console.error("Cannot read installer or evidence. Check files and JSON syntax.");
  process.exitCode = 1;
}
