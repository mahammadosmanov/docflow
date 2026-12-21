import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { makeStrings } from "../i18n";
import type { Bridge } from "../lib/bridge";
import { demoRfiFollowUpOperation as operation } from "../lib/demoOperations";
import { OperationScreen } from "./OperationScreen";

const s = makeStrings("en");
const button = (name: string) => screen.getByRole("button", { name });
const add = "Add CIV-0042 to shared exceptions";
const change = "settings/changeFollowUpException";
afterEach(() => { cleanup(); vi.restoreAllMocks(); });

async function openReview(save: () => Promise<{ok: boolean}>, offlineRefresh = false) {
  let previews = 0;
  const call = vi.fn(async (method: string, _params?: unknown) => {
    if (method === change) return save();
    if (method === "settings/followUpExceptions") return { shared: [], local: [] };
    if (method !== "engine/preview") return {};
    const manual = { enabled: false, selectable: false, disposition: "rfi.followUp.disposition.manualReview" };
    const rows = [
      { _rowId: "ready", rfiNo: "MEC-0011", enabled: true, selectable: true, disposition: "rfi.followUp.disposition.ready" },
      ...(!previews ? ["CIV-0042", "AZE-SUN-INT-QMS-RFI-CIV-0042", "ELE-0020", "CIV-0042/0043", "CIV-2000"].map((rfiNo, i) => ({ ...manual, _rowId: `review-${i}`, rfiNo })) : []),
    ];
    const warnings = offlineRefresh && previews === 1
      ? [{ key: "warn.rfi.followUp.exceptionCloudUnavailable", subject: "" }] : [];
    return { planId: `p${++previews}`, opId: operation.id, warnings, steps: [{ kind: "workbook_update", src: "log.xlsx", dst: "follow.xlsx", meta: {} }], meta: { editor: {
      kind: "recordTable", requiredFields: ["enabled"], rows, columns: [
        { key: "enabled", kind: "bool", labelKey: "rfi.followUp.column.enabled", disabledWhen: { field: "selectable", equals: false } },
        { key: "rfiNo", kind: "readonly", labelKey: "rfi.followUp.column.rfiNo" },
      ],
    } } };
  });
  const pending = vi.fn();
  render(<OperationScreen operation={operation} bridge={{ call } as unknown as Bridge} s={s} onBack={vi.fn()} onReview={vi.fn()} onPendingChange={pending} />);
  fireEvent.click(button(s.t("action.preview")));
  await screen.findAllByRole("button", { name: add });
  return { call, pending };
}

it("confirms one shared exception and requires a fresh preview even for keyboard Apply", async () => {
  const confirm = vi.spyOn(window, "confirm").mockReturnValueOnce(false).mockReturnValue(true);
  let finish!: (value: {ok: boolean}) => void;
  const { call, pending } = await openReview(() => new Promise(resolve => { finish = resolve; }));
  const first = screen.getAllByRole("button", { name: add })[0];
  fireEvent.click(first);
  expect(confirm).toHaveBeenCalledWith(expect.stringContaining("CIV-0042"));
  expect(call.mock.calls.some(([m]) => m === change)).toBe(false);
  expect(button(s.t("action.apply"))).toBeEnabled();
  fireEvent.click(first);
  fireEvent.click(first);
  expect(call.mock.calls.filter(([m]) => m === change)).toEqual([[change, { change: "addShared", code: "CIV-0042" }]]);
  expect(pending).toHaveBeenLastCalledWith(true, true);
  expect(button(s.t("action.cancel"))).toBeDisabled();
  fireEvent.keyDown(window, { key: "Escape" });
  fireEvent.keyDown(window, { key: "Enter", ctrlKey: true });
  expect(button(s.t("action.apply"))).toBeDisabled();
  finish({ ok: true });
  await screen.findByText(s.t("prefs.followUpExceptions.rowSaved", { code: "CIV-0042" }));
  expect(screen.getAllByRole("button", { name: /to shared exceptions/ })).toHaveLength(1);
  expect(button("Add ELE-0020 to shared exceptions")).toBeEnabled();
  fireEvent.keyDown(window, { key: "Enter", metaKey: true });
  expect(call.mock.calls.some(([m]) => m === "engine/apply" || m === "engine/revise")).toBe(false);
  expect(button(s.t("action.apply"))).toBeDisabled();
  fireEvent.click(button(s.t("prefs.followUpExceptions.returnToForm")));
  fireEvent.click(button(s.t("action.preview")));
  await waitFor(() => expect(button(s.t("action.apply"))).toBeEnabled());
  expect(call.mock.calls.filter(([m]) => m === "engine/preview")).toHaveLength(2);
});

it("keeps Apply blocked when a new preview cannot read the shared list", async () => {
  vi.spyOn(window, "confirm").mockReturnValue(true);
  const { call } = await openReview(async () => ({ ok: true }), true);
  for (const name of [add, "Add ELE-0020 to shared exceptions"]) {
    fireEvent.click(screen.getAllByRole("button", { name })[0]);
    await screen.findByRole("button", { name: s.t("prefs.followUpExceptions.returnToForm") });
  }
  expect(call.mock.calls.filter(([m]) => m === change).map(([, p]) => p)).toEqual([
    { change: "addShared", code: "CIV-0042" }, { change: "addShared", code: "ELE-0020" },
  ]);
  fireEvent.click(button(s.t("prefs.followUpExceptions.returnToForm")));
  fireEvent.click(button(s.t("action.preview")));
  expect(await screen.findByRole("button", { name: s.t("action.apply") })).toBeDisabled();
  fireEvent.keyDown(window, { key: "Enter", ctrlKey: true });
  expect(call.mock.calls.some(([method]) => method === "engine/apply")).toBe(false);
});

it("never claims success or allows stale Apply after an unconfirmed write", async () => {
  vi.spyOn(window, "confirm").mockReturnValue(true);
  await openReview(async () => ({ ok: false }));
  fireEvent.click(screen.getAllByRole("button", { name: add })[0]);
  expect(await screen.findByText(s.t("error.rfi.followUp.exceptionSaveUnconfirmed"))).toBeVisible();
  expect(button(s.t("action.apply"))).toBeDisabled();
  expect(screen.queryByText(s.t("prefs.followUpExceptions.rowSaved", { code: "CIV-0042" }))).toBeNull();
});
