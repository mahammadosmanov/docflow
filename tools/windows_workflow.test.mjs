import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";

const root = resolve(fileURLToPath(new URL("..", import.meta.url)));

test("a release tag requires successful main Quality evidence before signing", () => {
  const source = readFileSync(resolve(root, ".github/workflows/windows-release.yml"), "utf8");
  const beforeSigning = source.split("- name: Require the release signing configuration")[0];
  assert.ok(beforeSigning.includes("actions: read"));
  assert.ok(beforeSigning.includes("if: github.ref_type == 'tag'"));
  assert.ok(beforeSigning.includes("gh run list --workflow quality.yml --branch main --event push --commit $env:GITHUB_SHA"));
  assert.ok(beforeSigning.includes('$run.headSha -cne $env:GITHUB_SHA'));
  assert.ok(beforeSigning.includes('$run.status -ne "completed"'));
  assert.ok(beforeSigning.includes('$run.conclusion -ne "success"'));
  assert.ok(beforeSigning.includes('throw "Quality'));
});

test("Windows installer smoke launches the installed GUI before package verification", () => {
  const source = readFileSync(resolve(root, "tools/smoke_windows_installer.ps1"), "utf8");

  assert.match(source, /Start-Process\s+-FilePath\s+\$application\s+-PassThru/u);
  assert.match(source, /if\s*\(\$gui\.HasExited\)/u);
  assert.match(source, /Stop-Process\s+-Id\s+\$gui\.Id\s+-Force/u);
});

test("release tools use fileURLToPath instead of URL pathname on Windows", () => {
  for (const path of [
    "tools/checksum.mjs",
    "tools/license_audit.mjs",
    "tools/package_audit.mjs",
    "tools/version_manager.mjs",
    "tools/version_manager.test.mjs",
  ]) {
    const source = readFileSync(resolve(root, path), "utf8");
    assert.doesNotMatch(source, /new URL\([^\n]*import\.meta\.url\)\.pathname/u, path);
  }
});

test("CI workflows pin the verified Rust toolchain", () => {
  for (const path of [
    ".github/workflows/quality.yml",
    ".github/workflows/windows-release.yml",
  ]) {
    const source = readFileSync(resolve(root, path), "utf8");
    assert.match(
      source,
      /uses:\s+dtolnay\/rust-toolchain@[0-9a-f]{40} # master\s+with:\s+toolchain:\s+"1\.97\.1"\s+components:\s+rustfmt, clippy/u,
      path,
    );
    assert.doesNotMatch(source, /dtolnay\/rust-toolchain@stable/u, path);
  }
});

test("Windows backend tests report every failing integration binary", () => {
  const source = readFileSync(resolve(root, "tools/build_windows.ps1"), "utf8");

  assert.match(
    source,
    /@\("test", "--manifest-path", "src-tauri\/Cargo\.toml", "--no-fail-fast"\)/u,
  );
});

test("Windows package smoke waits for GUI-subsystem processes", () => {
  for (const path of ["tools/build_windows.ps1", "tools/smoke_windows_installer.ps1"]) {
    const source = readFileSync(resolve(root, path), "utf8");
    const smokeBlock = source
      .split("$smoke = Start-Process", 2)[1]
      ?.split("if ($smoke.ExitCode", 1)[0];
    assert.ok(smokeBlock, path);
    assert.match(smokeBlock, /"--package-smoke"/u, path);
    assert.match(smokeBlock, /\)\s+-Wait\s+-PassThru\s*$/u, path);
  }

  const sourceBuild = readFileSync(resolve(root, "tools/build_windows.ps1"), "utf8");
  const installedSmoke = readFileSync(resolve(root, "tools/smoke_windows_installer.ps1"), "utf8");
  assert.doesNotMatch(sourceBuild, /Invoke-Checked \(Resolve-Path \$application\)\.Path/u);
  assert.doesNotMatch(installedSmoke, /& \$application --package-smoke/u);
});

test("Windows release emits commit-bound install performance and artifact manifests", () => {
  const smoke = readFileSync(
    resolve(root, "tools/smoke_windows_installer.ps1"),
    "utf8",
  );
  const workflow = readFileSync(
    resolve(root, ".github/workflows/windows-release.yml"),
    "utf8",
  );

  for (const required of [
    "[string]$EvidencePath",
    "WaitForInputIdle",
    "coldStartMilliseconds",
    "peakWorkingSetBytes",
    "uninstallVerified",
    "ConvertTo-Json",
  ]) {
    assert.match(smoke, new RegExp(required.replace(/[.*+?^${}()|[\]\\]/gu, "\\$&")), required);
  }
  assert.match(workflow, /-EvidencePath\s+\$evidencePath/u);
  assert.match(workflow, /commitSha\s*=\s*\$env:GITHUB_SHA/u);
  assert.match(workflow, /installerSha256/u);
  assert.match(workflow, /installerSizeBytes/u);
  assert.match(workflow, /smokeEvidenceSha256/u);
  assert.match(workflow, /DocFlow-windows-x64-manifest\.json/u);
  assert.match(workflow, /DocFlow-windows-x64-smoke\.json/u);
  assert.match(workflow, /bundle\/nsis\/\*\.json/u);
});

test("Windows tagged release uploads the manifest-bound checksum sidecar unchanged", () => {
  const workflow = readFileSync(
    resolve(root, ".github/workflows/windows-release.yml"),
    "utf8",
  );
  const publishStep = workflow.split("      - name: Publish the tagged release", 2)[1];

  assert.ok(publishStep);
  assert.match(
    publishStep,
    /\$checksum = Get-Item -LiteralPath "\$\(\$installer\.FullName\)\.sha256"/u,
  );
  assert.match(publishStep, /\$checksumContent -cne "\$installerHash  \$\(\$installer\.Name\)"/u);
  assert.doesNotMatch(publishStep, /\$checksumPath = Join-Path \$env:RUNNER_TEMP/u);
});

test("manual Windows runs can deliver only to an exact unpublished draft", () => {
  const source = readFileSync(resolve(root, ".github/workflows/windows-release.yml"), "utf8");

  assert.match(source, /draft_delivery_tag:/u);
  assert.match(source, /gh api --method POST[^]*repos\/\$env:GITHUB_REPOSITORY\/releases/u);
  assert.match(source, /if \(-not \$release\.draft\)/u);
  assert.match(source, /\$release\.target_commitish -ne \$env:GITHUB_SHA/u);
  assert.match(source, /https:\/\/uploads\.github\.com\/repos\/\$env:GITHUB_REPOSITORY/u);
  assert.match(source, /Invoke-RestMethod[^]*-InFile \$asset\.FullName/u);
  assert.match(source, /for \(\$attempt = 1; \$attempt -le 3; \$attempt\+\+\)/u);
  assert.doesNotMatch(source, /--hostname uploads\.github\.com/u);
  assert.match(source, /releases\/\$\(\$release\.id\)\/assets/u);
  assert.match(source, /\$uploaded\.size -ne \$asset\.Length/u);
  assert.match(source, /\$uploaded\.size -ne \$expected\.Length/u);
});

test("Windows release signs the NSIS installer and publishes an immutable latest manifest", () => {
  const workflow = readFileSync(resolve(root, ".github/workflows/windows-release.yml"), "utf8");
  const build = readFileSync(resolve(root, "tools/build_windows.ps1"), "utf8");

  assert.match(workflow, /DOCFLOW_UPDATER_PUBLIC_KEY:\s+\$\{\{ vars\.DOCFLOW_UPDATER_PUBLIC_KEY \}\}/u);
  assert.match(workflow, /TAURI_SIGNING_PRIVATE_KEY:\s+\$\{\{ secrets\.TAURI_SIGNING_PRIVATE_KEY \}\}/u);
  assert.match(build, /tools\/updater_config\.mjs/u);
  assert.match(build, /\$\(\$installer\.FullName\)\.sig/u);
  assert.match(build, /--config", \$updaterConfigPath/u);
  assert.match(workflow, /tools\/update_manifest\.mjs/u);
  assert.match(workflow, /\$updateManifest/u);
  assert.match(workflow, /bundle\/nsis\/\*\.exe\.sig/u);
  assert.match(workflow, /releases\/download/u);
  assert.match(workflow, /\$\(\$installer\.FullName\)\.sig/u);
  assert.doesNotMatch(workflow, /\.nsis\.zip/u);
  assert.match(workflow, /Published release is missing exact asset/u);
});

test("CI workflows pin every action to an immutable commit SHA", () => {
  for (const path of [
    ".github/workflows/quality.yml",
    ".github/workflows/windows-release.yml",
  ]) {
    const source = readFileSync(resolve(root, path), "utf8");
    const uses = [...source.matchAll(/uses:\s+(\S+)/gu)].map((match) => match[1]);
    assert.ok(uses.length > 0, path);
    for (const action of uses) {
      assert.match(action, /^[\w.-]+\/[\w.-]+@[0-9a-f]{40}$/u, `${path}: ${action}`);
    }
  }
});

test("Windows release exposes the updater signing secret only to the signed build", () => {
  const workflow = readFileSync(resolve(root, ".github/workflows/windows-release.yml"), "utf8");
  const build = readFileSync(resolve(root, "tools/build_windows.ps1"), "utf8");
  const workflowEnv = workflow.split("\njobs:", 1)[0];

  assert.doesNotMatch(workflowEnv, /TAURI_SIGNING_PRIVATE_KEY/u);
  assert.match(workflow, /persist-credentials: false/u);
  assert.doesNotMatch(workflow, /choco install/u);
  assert.match(build, /@\("ci", "--ignore-scripts"\)/u);
  assert.match(build, /Remove-Item Env:TAURI_SIGNING_PRIVATE_KEY /u);
  const beforeBundle = build.split('$env:TAURI_SIGNING_PRIVATE_KEY = $signingKey', 1)[0];
  assert.match(beforeBundle, /Invoke-Checked \$npm @\("test"\)/u);
});
