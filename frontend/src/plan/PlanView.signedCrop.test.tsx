import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { makeStrings } from "../i18n";
import { type Plan } from "../types";
import { PlanView } from "./PlanView";

const PNG =
  "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";
const CODE = "AZE-SUN-INT-QMS-RFI-CIV-0064";

afterEach(cleanup);

function signedPlan(rereadKey: string): { plan: Plan; rows: Record<string, unknown>[] } {
  const rows = [
    {
      _rowId: "signed-1",
      enabled: true,
      code: CODE,
      confidence: 1,
      archiveFile: "signed-1-candidate-1",
      signedFile: "combined.pdf · page 1",
      coverCrop: PNG,
      rereadKey,
    },
  ];
  const plan: Plan = {
    planId: "plan-1",
    opId: "rfi.stage_signed_first_pages",
    steps: [],
    warnings: [],
    meta: {
      editor: {
        kind: "recordTable",
        titleKey: "rfi.signed.editor.title",
        rowCountKey: "rfi.signed.editor.rowCount",
        requiredFields: ["archiveFile"],
        columns: [
          { key: "code", labelKey: "rfi.signed.column.code", kind: "readonly" },
          {
            key: "rereadKey",
            labelKey: "rfi.fastScan.column.reread",
            kind: "readonly",
            display: "localizedKey",
          },
        ],
        rows,
      },
      pageComparisons: {},
      pagePreviewOmitted: 0,
    },
  };
  return { plan, rows };
}

function renderSigned(rereadKey: string) {
  const { plan, rows } = signedPlan(rereadKey);
  render(
    <PlanView
      plan={plan}
      s={makeStrings("en")}
      error=""
      onCancel={vi.fn()}
      onApply={vi.fn()}
      onEditorRowsChange={vi.fn()}
      editorRows={rows}
    />,
  );
}

describe("Stage signed first pages: scanned RFI No. evidence", () => {
  it("shows the scanned RFI No. cell and the second-read verdict like Fast RFI Scan", () => {
    renderSigned("rfi.fastScan.reread.differs");
    expect(screen.getByText("RFI No. as scanned")).toBeVisible();
    expect(screen.getByRole("img", { name: CODE })).toHaveAttribute("src", PNG);
    expect(screen.getByText("Differs — check")).toBeVisible();
    // The evidence must come before the table, or it falls below the window.
    expect(
      screen.getByRole("img", { name: CODE }).compareDocumentPosition(screen.getByRole("table")) &
        Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
  });
});
