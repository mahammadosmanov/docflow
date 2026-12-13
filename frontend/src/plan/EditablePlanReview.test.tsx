import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { makeStrings } from "../i18n";
import { EditablePlanTable } from "./EditablePlanTable";

const s = makeStrings("en");
const editor = { kind: "recordTable", columns: [
  { key: "name", labelKey: "rfi.editor.title", kind: "readonly" },
] };
const rows = [
  { name: "Ready", disposition: "rfi.followUp.disposition.ready", reasonKey: "warn.rfi.followUp.reason.readyLogSync", enabled: true },
  { name: "Conflict", disposition: "rfi.followUp.disposition.manualReview", selectable: false },
  { name: "Done", disposition: "rfi.followUp.disposition.alreadySynced", selectable: false, enabled: false },
  { name: "Skipped", enabled: false },
  { name: "Missing", disposition: "manual_review" },
];
const all = () => screen.getByRole("button", { name: s.t("filter.all") });
afterEach(cleanup);

it("blocks moves across hidden rows and bulk edits only the original selection", () => {
  const onChange = vi.fn();
  render(<EditablePlanTable editor={{ ...editor, reorderable: true, selectionEnabled: true,
    bulkEnabled: true, columns: [...editor.columns, { key: "note", labelKey: "rfi.editor.title" }],
  }} {...{ rows, s, onChange }} />);
  const moves = () => screen.getAllByRole("button", { name: /Move (up|down)/i });
  for (const button of moves()) expect(button).toBeDisabled();
  fireEvent.click(screen.getAllByRole("checkbox")[0]);
  fireEvent.click(all());
  expect(moves()[1]).toBeEnabled();
  fireEvent.change(screen.getByRole("searchbox"), { target: { value: "Conflict" } });
  for (const button of moves()) {
    expect(button).toBeDisabled();
    fireEvent.keyDown(button, { key: "Enter" });
    fireEvent.click(button);
  }
  expect(onChange).not.toHaveBeenCalled();
  fireEvent.change(screen.getByLabelText(s.t("editor.bulk.value")), { target: { value: "checked" } });
  fireEvent.click(screen.getByRole("button", { name: s.t("editor.bulk.apply") }));
  expect(onChange).toHaveBeenCalledWith([
    rows[0], { ...rows[1], note: "checked" }, rows[2], rows[3], { ...rows[4], note: "checked" },
  ]);
});

it("starts with just the exceptions and restores the full plan in one click", () => {
  const onChange = vi.fn();
  render(<EditablePlanTable {...{ editor, rows, s, onChange }} />);
  expect(screen.getByRole("button", { name: s.t("filter.manualReview") })).toHaveAttribute("aria-pressed", "true");
  expect(screen.getByText(s.t("table.filterCount", { filtered: 2, total: 5 }))).toBeVisible();
  expect(screen.getByRole("status")).toHaveTextContent(s.t("review.table.scope"));
  expect(screen.getByText("Conflict")).toBeVisible();
  expect(screen.getByText("Missing")).toBeVisible();
  fireEvent.change(screen.getByRole("searchbox"), { target: { value: "none" } });
  fireEvent.click(all());
  expect(screen.getAllByRole("row")).toHaveLength(6);
  expect(onChange).not.toHaveBeenCalled();
});

it("moves focus in visible order and wraps to the next visible exception without editing", () => {
  const onChange = vi.fn();
  render(<EditablePlanTable {...{ editor, rows, s, onChange }} />);
  fireEvent.click(all());
  const first = screen.getByText("Ready").closest("tr")!;
  expect(first).toHaveAttribute("tabindex", "0");
  first.focus();
  const key = (key: string, altKey = false) => fireEvent.keyDown(document.activeElement!, { key, altKey });
  key("j");
  expect(screen.getByText("Conflict").closest("tr")).toHaveFocus();
  key("k");
  expect(first).toHaveFocus();
  key("ArrowDown", true);
  expect(screen.getByText("Conflict").closest("tr")).toHaveFocus();
  key("ArrowDown", true);
  expect(screen.getByText("Missing").closest("tr")).toHaveFocus();
  key("k");
  expect(screen.getByText("Skipped").closest("tr")).toHaveFocus();
  key("j");
  key("ArrowDown", true);
  expect(screen.getByText("Conflict").closest("tr")).toHaveFocus();
  fireEvent.keyDown(document.activeElement!, { key: "f", metaKey: true });
  expect(screen.getByRole("searchbox")).toHaveFocus();
  expect(key("j")).toBe(true);
  expect(key("ArrowDown", true)).toBe(true);
  expect(onChange).not.toHaveBeenCalled();
});

it("focuses only missing required values, not disabled rows, and keeps focus during correction", () => {
  const editor = { kind: "recordTable", requiredFields: ["answer"], columns: [
    { key: "answer", labelKey: "rfi.editor.title" },
  ] };
  const props = { editor, rows: [{ answer: "ok" }, { answer: "", enabled: false }, { answer: "" }], s, onChange: vi.fn() };
  const { rerender } = render(<EditablePlanTable {...props} />);
  const input = screen.getByRole("textbox");
  input.focus();
  fireEvent.change(input, { target: { value: "a" } });
  rerender(<EditablePlanTable {...props} rows={[...props.rows.slice(0, 2), { answer: "a" }]} />);
  expect(screen.getByDisplayValue("a")).toBe(input);
  expect(input).toHaveFocus();
  expect(all()).toHaveAttribute("aria-pressed", "true");
});

it("leaves native controls alone and retains multi-selection when switching filters", () => {
  const onChange = vi.fn();
  render(<EditablePlanTable editor={{ ...editor, selectionEnabled: true, columns: [
    ...editor.columns, { key: "value", labelKey: "rfi.editor.title" },
  ] }} {...{ rows, s, onChange }} />);
  const [, a, b] = screen.getAllByRole("checkbox");
  fireEvent.click(a);
  a.focus();
  fireEvent.keyDown(a, { key: "j" });
  expect(b).toHaveFocus();
  expect(b).not.toBeChecked();
  fireEvent.click(b);
  fireEvent.click(all());
  expect(screen.getAllByRole("checkbox", { checked: true })).toHaveLength(2);
  const input = screen.getAllByRole("textbox")[0];
  input.focus();
  for (const event of [{ key: "j" }, { key: "k" }, { key: "ArrowDown", altKey: true }, { key: "f", ctrlKey: true }]) {
    expect(fireEvent.keyDown(input, event)).toBe(true);
    expect(input).toHaveFocus();
  }
  fireEvent.keyDown(a, { key: "f", ctrlKey: true });
  expect(screen.getByRole("searchbox")).toHaveFocus();
  expect(onChange).not.toHaveBeenCalled();
});

it.each([[rows[0], rows[2], rows[3]], [rows[1], rows[4]]].map((items) => ({ items })))(
  "keeps All when review cannot narrow the list usefully ($items.length rows)", ({ items }) => {
    render(<EditablePlanTable {...{ editor, rows: items, s, onChange: vi.fn() }} />);
    expect(all()).toHaveAttribute("aria-pressed", "true");
  },
);

it("shows both duplicate scan rows and invalid codes, without changing the source indices", () => {
  const code = "AZE-SUN-INT-QMS-RFI-CIV-0001";
  const rows = [{ code }, { code: "AZE-SUN-INT-QMS-RFI-CIV-0002" }, { code }, { code: "" }];
  const editor = { kind: "rfiScan", columns: [{ key: "code", labelKey: "rfi.editor.title" }] };
  const onChange = vi.fn();
  render(<EditablePlanTable {...{ editor, rows, s, onChange }} />);
  const inputs = screen.getAllByRole("textbox");
  expect(inputs).toHaveLength(3);
  const value = "AZE-SUN-INT-QMS-RFI-CIV-0003";
  fireEvent.change(inputs[1], { target: { value } });
  expect(onChange).toHaveBeenCalledWith([rows[0], rows[1], { code: value }, rows[3]]);
});
