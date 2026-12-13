#!/usr/bin/env node

import { existsSync, readdirSync, readFileSync, realpathSync } from "node:fs";
import { dirname, join, normalize, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const REPOSITORY_ROOT = resolve(fileURLToPath(new URL("..", import.meta.url)));
const REQUIRED_DOCUMENTS = [
  "AGENTS.md",
  "CLAUDE.md",
  "docs/README.md",
  "docs/PRODUCT.md",
  "docs/PRD.md",
  "docs/FEATURES.md",
  "docs/RFI_DOMAIN.md",
  "docs/SAFETY_AND_STATE.md",
  "docs/EDITOR_CONTRACT.md",
  "docs/ARCHITECTURE.md",
  "docs/IPC_PROTOCOL.md",
  "docs/TRACEABILITY.md",
  "docs/DECISIONS.md",
  "docs/KNOWN_ISSUES.md",
  "docs/RELEASE_SAFETY.md",
  "docs/WINDOWS_RUNBOOK.md",
  "docs/ACCEPTANCE_KIT.md",
];

// Mirror operation_registry in src-tauri/src/registry.rs, not the historical protocol fixture.
const REGISTERED_OPERATIONS = [
  "files.batch_print",
  "rfi.follow_up_sync",
  "rfi.generate_concrete_documents",
  "rfi.group_files",
  "rfi.log_add",
  "rfi.normalize_pdf_orientation",
  "rfi.process_scans_fast_covers",
  "rfi.stage_signed_first_pages",
  "templates.generate_document",
];

// ADR 0060: check live instructions, not dated specs, ADRs or archived records.
const RETIRED_WORKFLOWS = [
  /\b(?:files\.replica_publish|rfi\.(?:system_sync|complete_status_sync|publish_status|outlook_reply_draft))\b/iu,
  /\b(?:replica (?:automation|publication|publishing)|action queue|queue-prepared|inbox watcher)\b/iu,
  /\b(?:Outlook Reply All|Completion Status Sync|Analyze RFI System|RFI System Sync|Prepare RFIs for Publishing|Publish RFI status|Mark Completed RFIs)\b/iu,
];

function auditActiveInstructions(root, failures) {
  const features = readFileSync(join(root, "docs/FEATURES.md"), "utf8");
  const catalog = features.split("## Registered operations")[1]?.split("\n## ")[0] ?? "";
  const ids = Array.from(catalog.matchAll(/^\|\s*`([^`]+)`\s*\|/gmu), (match) => match[1]);
  if (ids.sort().join("\n") !== REGISTERED_OPERATIONS.join("\n")) {
    failures.push(`docs/FEATURES.md: expected registered operations: ${REGISTERED_OPERATIONS.join(", ")}`);
  }

  const docs = readdirSync(join(root, "docs")).filter((name) => name.endsWith(".md"));
  for (const path of ["AGENTS.md", "CLAUDE.md", ...docs.map((name) => `docs/${name}`)]) {
    const text = readFileSync(join(root, path), "utf8");
    // Keep retirement notices with their wrapped lines, but isolate list and table entries.
    for (const block of text.split(/\r?\n(?:\s*\r?\n|(?=[|#-]|\d+\. ))/u)) {
      const entry = block.replace(/\s+/gu, " ");
      if (/\b(?:retired|retires|no active command routes)\b/iu.test(entry)) continue;
      for (const pattern of RETIRED_WORKFLOWS) {
        const match = entry.match(pattern);
        if (match) failures.push(`${path}: retired workflow in active instructions: ${match[0]}`);
      }
    }
  }
}

function normalized(path) {
  return normalize(path).replaceAll("\\", "/");
}

export function auditDocumentation(root = REPOSITORY_ROOT) {
  const failures = [];
  for (const path of REQUIRED_DOCUMENTS) {
    if (!existsSync(join(root, path))) failures.push(`required document is missing: ${path}`);
  }
  if (failures.length > 0) return failures;
  auditActiveInstructions(root, failures);

  const mapPath = join(root, "docs/README.md");
  const map = readFileSync(mapPath, "utf8");
  for (const match of map.matchAll(/\[[^\]]+\]\(([^)#]+)(?:#[^)]+)?\)/gu)) {
    const target = resolve(dirname(mapPath), match[1]);
    const relativeTarget = normalized(relative(root, target));
    if (relativeTarget.startsWith("../") || !existsSync(target)) {
      failures.push(`docs/README.md has a broken local link: ${match[1]}`);
    }
  }


  const prd = readFileSync(join(root, "docs/PRD.md"), "utf8");
  const traceability = readFileSync(join(root, "docs/TRACEABILITY.md"), "utf8");
  for (let index = 1; index <= 25; index += 1) {
    const id = `DF-${String(index).padStart(3, "0")}`;
    if (!prd.includes(`**${id} `)) failures.push(`PRD requirement is missing: ${id}`);
    if (!traceability.includes(id)) failures.push(`requirement has no traceability owner: ${id}`);
  }

  return failures;
}

function main() {
  const failures = auditDocumentation();
  if (failures.length > 0) {
    for (const failure of failures) console.error(`ERROR: ${failure}`);
    return 1;
  }
  console.log("DocFlow documentation contract: OK");
  return 0;
}

if (process.argv[1] && realpathSync(process.argv[1]) === realpathSync(fileURLToPath(import.meta.url))) {
  process.exitCode = main();
}
