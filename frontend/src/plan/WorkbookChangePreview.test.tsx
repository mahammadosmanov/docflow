import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it } from "vitest";
import { makeStrings } from "../i18n";
import type { Plan } from "../types";
import { WorkbookChangePreview } from "./WorkbookChangePreview";

const s = makeStrings("en");
const plan: Plan = {
  planId: "one", opId: "sync", warnings: [], meta: {},
  steps: [{
    kind: "workbook_update", src: null, dst: null, noteKey: null,
    meta: { syncStep: { workbookKind: "rfiLog", updates: { CIV: {
      a: { row: 2, col: 1, rowId: "a", expectedValue: "", replacementValue: "Pending" },
      b: { row: 3, col: 1, rowId: "b", expectedValue: "Pending", replacementValue: "Sent" },
      c: { row: 4, col: 1, rowId: "c", expectedValue: "Closed", replacementValue: "" },
    } } } },
  }],
};

afterEach(cleanup);

it("combines search and change type without narrowing the approved plan", () => {
  const original = JSON.stringify(plan);
  const { rerender } = render(<WorkbookChangePreview plan={plan} s={s} />);
  fireEvent.click(screen.getByText(s.t("plan.workbookChanges.title")));
  const search = screen.getByRole("searchbox", { name: s.t("diff.search") });
  fireEvent.change(search, { target: { value: "pending" } });
  expect(screen.getAllByRole("row")).toHaveLength(3);
  fireEvent.change(screen.getByLabelText(s.t("diff.kind")), { target: { value: "replace" } });
  expect(screen.getAllByRole("row")).toHaveLength(2);
  expect(screen.getByText("CIV!A3").closest("tr")).toHaveTextContent("PendingSent");
  expect(screen.getByText(s.t("plan.workbookChanges.count", { count: 3 }))).toBeInTheDocument();
  fireEvent.change(search, { target: { value: "CIV!A4" } });
  expect(screen.getByText(s.t("diff.noMatches"))).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: s.t("action.clear") }));
  expect(screen.getAllByRole("row")).toHaveLength(4);
  fireEvent.change(search, { target: { value: "CIV!A2" } });
  expect(screen.getAllByRole("row")).toHaveLength(2);
  rerender(<WorkbookChangePreview plan={{ ...plan, planId: "two" }} s={s} />);
  expect(screen.getByLabelText(s.t("diff.search"))).toHaveValue("");
  expect(JSON.stringify(plan)).toBe(original);
});
