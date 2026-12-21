import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { useState } from "react";
import { afterEach, expect, it, vi } from "vitest";
import { makeStrings } from "../i18n";
import { EditablePlanTable } from "./EditablePlanTable";

const s = makeStrings("en");
const editor = {
  kind: "recordTable", selectionEnabled: true,
  columns: [{ key: "name", labelKey: "rfi.editor.title", kind: "readonly" }],
};
const records = (count: number) => Array.from({ length: count }, (_, i) => ({
  _rowId: `id-${i}`, rfiNo: `group-${i}`, name: `Record ${i + 1}.`,
}));
afterEach(cleanup);

// Compare identical synthetic mounts and selection updates in jsdom. Gate on DOM size, not host speed.
it.each([500, 5000])("bounds the mounted review for %i rows", (count) => {
  const rows = records(count);
  const start = performance.now();
  const { container } = render(<EditablePlanTable {...{ editor, rows, s }} onChange={vi.fn()} />);
  const mounted = performance.now();
  const body = container.querySelector("tbody")!;
  fireEvent.click(body.querySelector("input")!);
  const selected = performance.now();
  console.info({ count, rendered: body.rows.length, mountMs: mounted - start, selectMs: selected - mounted });
  expect(body.rows.length).toBe(50);
  expect(body.querySelector("input")).toBeChecked();
}, 60000);

it("keeps the last correction mounted when automatic review expands to all pages", () => {
  const rows = records(90).map((row, i) => ({ ...row, answer: i === 87 ? "" : "ok" }));
  const config = { ...editor, requiredFields: ["answer"],
    columns: [{ key: "answer", labelKey: "rfi.editor.title" }] };
  const onChange = vi.fn();
  const { rerender } = render(<EditablePlanTable editor={config} {...{ rows, s, onChange }} />);
  const input = screen.getByRole("textbox");
  input.focus();
  fireEvent.change(input, { target: { value: "a" } });
  const updated = onChange.mock.calls[0][0];
  expect(updated[87].answer).toBe("a");
  rerender(<EditablePlanTable editor={config} rows={updated} {...{ s, onChange }} />);
  expect(input).toHaveFocus();
  expect(selectRow(88)).toBeVisible();
  fireEvent.click(screen.getByText(s.t("review.page.previous")));
  expect(selectRow(1)).toBeVisible();
});

it.each([true, false])("navigates across pages and wraps only matching issues (selection: %s)", (selectionEnabled) => {
  const rows = records(108).map((row, i) => ({ ...row,
    enabled: i !== 60, disposition: [0, 60, 104].includes(i) ? "manual_review" : "ready",
  }));
  const onChange = vi.fn();
  render(<EditablePlanTable editor={{ ...editor, selectionEnabled }} {...{ rows, s, onChange }} />);
  fireEvent.click(screen.getByText(s.t("filter.changes")));
  const stop = (row: number) => selectionEnabled ? selectRow(row)
    : screen.getByText(`Record ${row}.`).closest("tr")!;
  const key = (key: string, altKey = false) => fireEvent.keyDown(document.activeElement!, { key, altKey });
  stop(50).focus();
  key("j");
  expect(stop(51)).toHaveFocus();
  key("k");
  expect(stop(50)).toHaveFocus();
  key("ArrowDown", true);
  expect(stop(105)).toHaveFocus();
  key("ArrowDown", true);
  expect(stop(1)).toHaveFocus();
  expect(onChange).not.toHaveBeenCalled();
});

it("shows Next unresolved and wraps over unresolved rows without editing", () => {
  const rows = records(5).map((row, i) => ({ ...row,
    disposition: i === 0 || i === 2 ? "manual_review" : "ready",
  }));
  const onChange = vi.fn();
  render(<EditablePlanTable editor={{ ...editor, selectionEnabled: false }} {...{ rows, s, onChange }} />);
  const nextUnresolved = () => screen.getByRole("button", { name: s.t("issues.nextUnresolved") });
  const row = (number: number) => screen.getByText(`Record ${number}.`).closest("tr")!;
  fireEvent.click(nextUnresolved());
  expect(row(1)).toHaveFocus();
  fireEvent.click(nextUnresolved());
  expect(row(3)).toHaveFocus();
  fireEvent.click(nextUnresolved());
  expect(row(1)).toHaveFocus();
  expect(onChange).not.toHaveBeenCalled();
});

const selectRow = (row: number) => screen.getByLabelText(s.t("editor.selectRow", { row }));
const next = () => screen.getByText(s.t("review.page.next"));

it.each([
  { key: "j", from: 50, to: 51 },
  { key: "k", from: 51, to: 50 },
  { key: "ArrowDown", from: 50, to: 51 },
  { key: "j", from: 50, to: 51, resolves: true },
])("releases the Review pin after Space then $key across pages (%#)", ({ key, from, to, resolves }) => {
  const rows = records(52).map((row, i) => ({ ...row, enabled: true,
    answer: resolves && i === 49 ? "" : "ok",
    disposition: i === 51 || (resolves && i === 49) ? "ready" : "manual_review",
  }));
  const config = { ...editor, selectionEnabled: false, requiredFields: ["answer"] };
  const onChange = vi.fn();
  const { rerender } = render(<EditablePlanTable editor={config} {...{ rows, s, onChange }} />);
  if (from === 51) fireEvent.click(next());
  const stop = (row: number) => screen.getByText(`Record ${row}.`).closest("tr")!;
  stop(from).focus();
  fireEvent.keyDown(stop(from), { key: " " });
  const updated = onChange.mock.calls[0][0];
  expect(updated[from - 1].enabled).toBe(false);
  rerender(<EditablePlanTable editor={config} rows={updated} {...{ s, onChange }} />);
  fireEvent.keyDown(document.activeElement!, { key, altKey: key === "ArrowDown" });
  expect(stop(to)).toHaveFocus();
  expect(onChange).toHaveBeenCalledTimes(1);
});

function ReorderablePlan() {
  const [rows, setRows] = useState<Record<string, unknown>[]>(() => records(52));
  return <EditablePlanTable editor={{ ...editor, reorderable: true }} {...{ rows, s }} onChange={setRows} />;
}

it("follows a moved record within a page and across rows 50 and 51 in both directions", () => {
  render(<ReorderablePlan />);
  const moved = () => screen.getByText("Record 49.").closest("tr")!;
  const move = (direction: "Up" | "Down") =>
    fireEvent.click(within(moved()).getByLabelText(s.t(`action.move${direction}`)));
  move("Down");
  expect(moved()).toContainElement(selectRow(50));
  move("Down");
  expect(moved()).toContainElement(selectRow(51));
  expect(selectRow(51)).toHaveFocus();
  move("Up");
  expect(moved()).toContainElement(selectRow(50));
  expect(selectRow(50)).toHaveFocus();
});

it("pages matching rows without changing source indexes, bulk selection or approval scope", () => {
  const rows = records(104).map((row, i) => ({ ...row, enabled: i % 2 === 1 }));
  const onChange = vi.fn();
  const config = { ...editor, bulkEnabled: true, reorderable: true,
    columns: [...editor.columns, { key: "note", labelKey: "rfi.editor.title" }] };
  const { container } = render(<EditablePlanTable editor={config} {...{ rows, s, onChange }} />);
  expect(screen.getByText(s.t("review.table.scope"))).toBeVisible();
  fireEvent.click(next());
  fireEvent.click(screen.getByText(s.t("filter.changes")));
  expect(selectRow(2)).toBeVisible();
  expect(screen.getAllByLabelText(s.t("action.moveDown"))[0]).toBeDisabled();
  fireEvent.click(container.querySelector("thead input")!);
  fireEvent.click(next());
  expect(selectRow(102)).toBeChecked();
  expect(next()).toBeDisabled();
  fireEvent.click(selectRow(104));
  fireEvent.change(screen.getByRole("searchbox"), { target: { value: "Record" } });
  expect(selectRow(2)).toBeChecked();
  expect(onChange).not.toHaveBeenCalled();
  fireEvent.change(screen.getByLabelText(s.t("editor.bulk.value")), { target: { value: "checked" } });
  fireEvent.click(screen.getByText(s.t("editor.bulk.apply")));
  expect(onChange).toHaveBeenCalledWith(rows.map((row, i) =>
    row.enabled && i !== 103 ? { ...row, note: "checked" } : row));
});
