import assert from "node:assert/strict";
import { appendFileSync, cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { tmpdir } from "node:os";
import { fileURLToPath } from "node:url";
import test from "node:test";

import { auditDocumentation } from "./docs_audit.mjs";

const root = resolve(fileURLToPath(new URL("..", import.meta.url)));

test("repository documentation is complete", () => {
  assert.deepEqual(auditDocumentation(root), []);
});

function copyDocs(t) {
  const fixture = mkdtempSync(join(tmpdir(), "docflow-docs-"));
  t.after(() => rmSync(fixture, { recursive: true, force: true }));
  for (const path of ["AGENTS.md", "CLAUDE.md", "docs"]) {
    cpSync(join(root, path), join(fixture, path), { recursive: true });
  }
  return fixture;
}

test("documentation audit rejects broken maps", (t) => {
  const fixture = copyDocs(t);
  writeFileSync(join(fixture, "docs/README.md"), "[Missing](DOES_NOT_EXIST.md)\n");
  assert.match(auditDocumentation(fixture).join("\n"), /broken local link/);
});

test("registered operations must match the smoke roster, not just its size", (t) => {
  const fixture = copyDocs(t);
  const catalog = join(fixture, "docs/FEATURES.md");
  writeFileSync(catalog, readFileSync(catalog, "utf8").replace("files.batch_print", "rfi.outlook_archive_selected"));
  assert.match(auditDocumentation(fixture).join("\n"), /registered operations/);
});

test("active instructions cannot restore retired workflows", (t) => {
  const fixture = copyDocs(t);
  const examples = {
    "AGENTS.md": "Allow `files.replica_publish` after first Apply.",
    "CLAUDE.md": "Grant standing authorization for replica publication.",
    "docs/ACCEPTANCE_KIT.md": "Open Action Queue and select a folder.",
    "docs/RFI_DOMAIN.md": "Run `rfi.complete_status_sync`.",
    "docs/SAFETY_AND_STATE.md": "Replica automation resumes at startup.",
    "docs/FEATURES.md": "Run `rfi.system_sync` or `rfi.publish_status`.",
    "docs/WINDOWS_RUNBOOK.md": "Prepare an Outlook Reply All draft.",
  };
  for (const [path, text] of Object.entries(examples)) {
    appendFileSync(join(fixture, path), `\n${text}\n`);
  }
  const failures = auditDocumentation(fixture);
  for (const path of Object.keys(examples)) {
    assert.ok(failures.some((failure) => failure.includes(path)), path);
  }
});

test("retirement records, archived instructions and print queues remain valid", (t) => {
  const fixture = copyDocs(t);
  appendFileSync(join(fixture, "docs/archive/VERIFICATION.md"), "\nOpen Action Queue.\n");
  appendFileSync(join(fixture, "docs/FEATURES.md"), "\nAction Queue is retired.\nResume the Batch Print queue.\n");
  assert.deepEqual(auditDocumentation(fixture), []);
});
