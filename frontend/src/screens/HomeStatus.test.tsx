import { fireEvent, render, screen } from "@testing-library/react";
import { expect, it } from "vitest";
import { App } from "../App";
import { makeStrings } from "../i18n";
import { interceptMockBridge, registerAppTestCleanup, signIn } from "../test/appTestSupport";
import { signedByDiscipline } from "./useRfiEvidence";

registerAppTestCleanup();
const t = (key: string, values?: Record<string, string | number>) => makeStrings("tr").t(key, values);
const file = (stage: "original" | "signed") => ({ path: `${stage}.pdf`, stage, checked: true, duplicateGroup: null });
const row = (code: string, stage: "original" | "signed") => ({
  code: `AZE-SUN-INT-QMS-RFI-${code}`, files: [file(stage)], conflict: false, incomplete: true,
});

it("counts only rows with a signed document for each discipline", () => {
  expect(signedByDiscipline([row("CIV-0001", "signed"), row("CIV-0002", "original"), row("PRC-0001", "signed")])).toEqual([
    { discipline: "CIV", total: 2, signed: 1 },
    { discipline: "MEC", total: 0, signed: 0 },
    { discipline: "ELE", total: 0, signed: 0 },
    { discipline: "PRC", total: 1, signed: 1 },
  ]);
});

it("reads one chosen folder and shares the snapshot between Home and RFI status", async () => {
  const call = interceptMockBridge(() => ({ handled: false }));
  render(<App />);
  await signIn();
  const scans = () => call.mock.calls.filter(([method]) => method === "rfi/dashboard");
  expect(scans()).toHaveLength(0);
  fireEvent.click(screen.getByRole("button", { name: t("dashboard.choose") }));
  expect(await screen.findByText("1 / 2")).toBeVisible();
  fireEvent.click(screen.getByRole("button", { name: t("home.status.open") }));
  expect(await screen.findByText("AZE-SUN-INT-QMS-RFI-MEC-0001")).toBeVisible();
  expect(scans()).toHaveLength(1);
});

it("shows partial coverage and read failures on Home", async () => {
  let fail = true;
  interceptMockBridge((method) => method === "rfi/dashboard"
    ? { handled: true, value: fail
      ? Promise.reject(new Error("/private/folder"))
      : { rows: [row("CIV-0001", "signed")], partial: true, visited: 1 } }
    : { handled: false });
  render(<App />);
  await signIn();
  fireEvent.click(screen.getByRole("button", { name: t("dashboard.choose") }));
  expect(await screen.findByText(t("dashboard.failed"))).toBeVisible();
  expect(document.body.textContent).not.toContain("/private/folder");
  fail = false;
  fireEvent.click(screen.getByRole("button", { name: t("dashboard.choose") }));
  expect(await screen.findByText(t("dashboard.partial"))).toBeVisible();
});
