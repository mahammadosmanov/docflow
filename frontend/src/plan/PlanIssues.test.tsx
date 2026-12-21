import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { makeStrings } from "../i18n";
import type { Plan } from "../types";
import { PlanView } from "./PlanView";

const s = makeStrings("en");
const base: Plan = { planId: "preview", opId: "files.batch_print", steps: [], warnings: [], meta: {} };
const props = { s, error: "", onCancel: vi.fn(), onApply: vi.fn() };
const center = () => within(screen.getByRole("region", { name: s.t("issues.title") }));
afterEach(cleanup);

it("pages repeated warnings and searches across the full read-only preview", () => {
  const warnings = Array.from({ length: 501 }, (_, i) => ({
    key: "warn.exists", subject: i === 500 ? "Final.pdf" : "repeat.pdf",
  }));
  const { rerender } = render(<PlanView {...props} plan={{ ...base, warnings }} />);
  expect(center().getAllByRole("listitem")).toHaveLength(25);
  fireEvent.click(center().getByRole("button", { name: s.t("review.page.next") }));
  expect(center().getByText(s.t("review.page.position", { page: 2, pages: 21 }))).toBeVisible();
  fireEvent.change(center().getByRole("searchbox"), { target: { value: "FINAL" } });
  expect(center().getByText("Final.pdf")).toBeVisible();
  expect(center().getAllByRole("listitem")).toHaveLength(1);
  rerender(<PlanView {...props} plan={{ ...base, planId: "next", warnings: warnings.slice(0, 1) }} />);
  expect(center().getByText("repeat.pdf")).toBeVisible();
  rerender(<PlanView {...props} plan={base} />);
  expect(screen.queryByRole("region", { name: s.t("issues.title") })).toBeNull();
});
const code = "AZE-SUN-INT-QMS-RFI-CIV-0001";
const scan = { ...base, opId: "rfi.fast_scan", meta: { editor: {
  kind: "rfiScan", columns: [{ key: "code", labelKey: "rfi.signed.column.code" }],
} } };
function filter(kind: string) {
  fireEvent.change(center().getByRole("combobox", { name: s.t("issues.filter") }), { target: { value: kind } });
}

it("reports each exact duplicate scan ID without repairing malformed values or padding short IDs", () => {
  const rows = [code, `${code.slice(0, -4)}1`, code, code.toLowerCase(), ` ${code}`, ""].map((code) => ({ code }));
  const onChange = vi.fn();
  const { rerender } = render(<PlanView {...props} plan={scan} editorRows={rows} onEditorRowsChange={onChange} />);
  filter("duplicate");
  expect(center().getAllByRole("listitem")).toHaveLength(2);
  filter("incomplete");
  expect(center().getAllByRole("listitem")).toHaveLength(3);
  expect(screen.getByRole("button", { name: s.t("action.apply") })).toBeDisabled();
  expect(onChange).not.toHaveBeenCalled();
  rerender(<PlanView {...props} plan={scan} editorRows={rows.slice(0, 2)} onEditorRowsChange={onChange} />);
  expect(screen.queryByRole("region", { name: s.t("issues.title") })).toBeNull();
});
it("distinguishes conflicts, manual review and missing fields from ready groups and disabled records", () => {
  const editor = { kind: "recordTable", requiredFields: ["archiveFile"], selectionEnabled: true,
    columns: [{ key: "rfiNo", labelKey: "rfi.signed.column.code", kind: "readonly" }] };
  const plan = { ...base, meta: { editor }, warnings: [{ key: "warn.exists", subject: "taken.pdf" }] };
  const rows = [
    { rfiNo: code, enabled: true, archiveFile: "a", disposition: "ready", reasonKey: "ready" },
    { rfiNo: code, enabled: false, disposition: "alreadySynced", selectable: false },
    { rfiNo: "CIV-0003", enabled: false, disposition: "manualReview", reasonKey: "warn.rfi.followUp.reason.sourceConflict" },
    { rfiNo: "CIV-0004", enabled: false, disposition: "manual_review" },
    { rfiNo: "CIV-0005", enabled: true, archiveFile: "  " },
  ];
  render(<PlanView {...props} plan={plan} editorRows={rows} onEditorRowsChange={vi.fn()} />);
  expect(center().getAllByRole("listitem")).toHaveLength(4);
  filter("conflict");
  expect(center().getAllByRole("listitem")).toHaveLength(2);
  expect(center().getByText("CIV-0003")).toBeVisible();
  filter("review");
  expect(center().getByText("CIV-0004")).toBeVisible();
  filter("incomplete");
  expect(center().getByText("CIV-0005")).toBeVisible();
  filter("duplicate");
  expect(center().queryByRole("listitem")).toBeNull();
});
it("focuses by original row index, never by filtered position or a repeated code", () => {
  const rows = [code, "AZE-SUN-INT-QMS-RFI-CIV-1234", code].map((code) => ({ code }));
  const onChange = vi.fn();
  render(<PlanView {...props} plan={scan} editorRows={rows} onEditorRowsChange={onChange} />);
  const go = () => within(center().getAllByRole("listitem")[1]).getByRole("button");
  fireEvent.click(go());
  expect(document.activeElement).toHaveAttribute("name", "code-2");
  fireEvent.click(screen.getByRole("button", { name: s.t("filter.changes") }));
  fireEvent.click(go());
  expect(center().getByText(s.t("issues.hidden"))).toBeVisible();
  expect(screen.getByRole("button", { name: s.t("filter.changes") })).toHaveAttribute("aria-pressed", "true");
  expect(onChange).not.toHaveBeenCalled();
  expect(props.onApply).not.toHaveBeenCalled();
});
it("jumps to an off-page duplicate by original row index without changing selection", () => {
  const editor = { kind: "rfiScan", selectionEnabled: true, columns: [{ key: "code", labelKey: "rfi.signed.column.code" }] };
  const rows = Array.from({ length: 120 }, (_, i) => ({ code: `AZE-SUN-INT-QMS-RFI-CIV-${String(i === 109 ? 1 : i + 1).padStart(4, "0")}` }));
  const onChange = vi.fn();
  render(<PlanView {...props} plan={{ ...scan, meta: { editor } }} editorRows={rows} onEditorRowsChange={onChange} />);
  const selected = screen.getByRole("checkbox", { name: s.t("editor.selectRow", { row: 1 }) });
  fireEvent.click(selected);
  fireEvent.click(screen.getByRole("button", { name: s.t("filter.all") }));
  fireEvent.click(center().getByRole("button", { name: s.t("issues.jump", { row: 110 }) }));
  expect(document.activeElement).toHaveAttribute("name", "code-109");
  expect(selected).toBeChecked();
  expect(onChange).not.toHaveBeenCalled();
  expect(props.onApply).not.toHaveBeenCalled();
});
it("preserves signed comparison only for one exact, unambiguous warning code", () => {
  const second = "AZE-SUN-INT-QMS-RFI-MEC-0002";
  const editor = { kind: "recordTable", columns: [] };
  const rows = [code, second].map((code) => ({ code, _rowId: code, enabled: true }));
  const warnings = [code, `${second} ${code}`, `x${code}`, code.toLowerCase(), `${code}0`]
    .map((subject) => ({ key: "warn.rfi.archiveAmbiguous", subject }));
  const plan = { ...base, opId: "rfi.stage_signed_first_pages", meta: { editor }, warnings };
  const { rerender } = render(<PlanView {...props} plan={plan} editorRows={rows} onEditorRowsChange={vi.fn()} />);
  const related = () => center().queryAllByRole("button", { name: s.t("plan.warnings.focus") });
  expect(related()).toHaveLength(1);
  rerender(<PlanView {...props} plan={plan} editorRows={[...rows, { code, _rowId: "duplicate" }]} onEditorRowsChange={vi.fn()} />);
  expect(related()).toHaveLength(0);
});
it("keeps exact warning-type filtering alongside review categories", () => {
  const warnings = Array.from({ length: 6 }, (_, n) => ({ key: n ? "warn.exists" : "warn.no_code", subject: `File ${n}` }));
  render(<PlanView {...props} plan={{ ...base, warnings }} />);
  fireEvent.change(center().getByRole("combobox", { name: s.t("plan.warnings.type") }), { target: { value: "warn.no_code" } });
  expect(center().getAllByRole("listitem")).toHaveLength(1);
  expect(center().getByText("File 0")).toBeVisible();
  filter("conflict");
  expect(center().getAllByRole("listitem")).toHaveLength(5);
});
it("links a warning only to a unique exact ID without selecting the row or changing approval", () => {
  const editor = { kind: "recordTable", columns: [], selectionEnabled: true };
  const warnings = [code, ` ${code}`, code.toLowerCase()].map((subject) => ({ subject, key: "warn.no_code" }));
  const plan = { ...base, warnings, meta: { editor } };
  const rows = [{ rfiNo: code, enabled: true }];
  const onChange = vi.fn();
  const { rerender } = render(<PlanView {...props} plan={plan} editorRows={rows} onEditorRowsChange={onChange} />);
  fireEvent.click(center().getByRole("button"));
  const selection = screen.getByRole("checkbox", { name: s.t("editor.selectRow", { row: 1 }) });
  expect(selection).toHaveFocus();
  expect(selection).not.toBeChecked();
  expect(onChange).not.toHaveBeenCalled();
  expect(screen.getByRole("button", { name: s.t("action.apply") })).toBeEnabled();
  rerender(<PlanView {...props} plan={plan} editorRows={[...rows, { rfiNo: code }]} onEditorRowsChange={onChange} />);
  expect(center().queryByRole("button")).toBeNull();
});
