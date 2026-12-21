import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, expect, it } from "vitest";
import { makeStrings } from "../i18n";
import type { Plan } from "../types";
import { BatchPerformanceSummary } from "./PlanSummaries";

afterEach(cleanup);

it("shows measured time and avoids duplicating native scan index counters", () => {
  const plan: Plan = {
    planId: "one", opId: "rfi.process_scans_fast_covers", steps: [], warnings: [],
    meta: { batchReport: { elapsedMs: 1234, failed: 2 }, scanIndex: { analyzed: 8, failed: 2 } },
  };
  render(<BatchPerformanceSummary plan={plan} s={makeStrings("en")} />);
  expect(screen.getByText("1.2 s")).toBeInTheDocument();
  expect(screen.queryByText("8")).not.toBeInTheDocument();
  expect(screen.queryByText("2")).not.toBeInTheDocument();
});

it("does not show scan index only data or reports from other plans", () => {
  const plan: Plan = { planId: "two", opId: "files.batch_print", steps: [], warnings: [], meta: { scanIndex: { reused: 3 } } };
  const { container } = render(<BatchPerformanceSummary plan={plan} s={makeStrings("en")} />);
  expect(container).toBeEmptyDOMElement();
});

it("shows the slowest measured phase and this plan's OCR cache counts", () => {
  const plan: Plan = {
    planId: "three", opId: "rfi.process_scans_fast_covers", steps: [], warnings: [],
    meta: { batchReport: { elapsedMs: 10, slowestPhase: "scan_ocr", failed: 3 }, ocrCache: { reused: 12, analyzed: 4 } },
  };
  render(<BatchPerformanceSummary plan={plan} s={makeStrings("en")} />);
  expect(screen.getByText("0.0 s")).toBeInTheDocument();
  expect(screen.getByText("3")).toBeVisible();
  expect(screen.getByText("12")).toBeVisible();
  expect(screen.getByText("4")).toBeVisible();
  expect(screen.getByText("Reading PDFs with OCR")).toBeVisible();
});
