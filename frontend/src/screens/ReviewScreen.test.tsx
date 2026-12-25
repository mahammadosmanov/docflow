import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { makeStrings } from "../i18n";
import type { Bridge } from "../lib/bridge";
import type { PathSelection, ReviewItem } from "../types";
import { ReviewScreen } from "./ReviewScreen";

const s = makeStrings("en");
const destination = { selectionId: "dest", name: "out", displayPath: "/out" } as PathSelection;
const item: ReviewItem = {
  selectionId: "file-1",
  path: "/in/a.pdf",
  name: "a.pdf",
  code: "A-1",
  confidence: 0.9,
  targetExists: true,
};

describe("ReviewScreen", () => {
  afterEach(cleanup);

  it("warns that a move replaces an existing destination file", async () => {
    const bridge = {
      call: vi.fn().mockResolvedValue([item]),
    } as unknown as Bridge;
    render(
      <ReviewScreen bridge={bridge} destination={destination} s={s} onBack={vi.fn()} />,
    );
    const put = await screen.findByRole("button", { name: s.t("review.put") });
    expect(screen.queryByText(new RegExp(s.t("review.willReplace")))).toBeNull();
    fireEvent.click(put);
    await waitFor(() =>
      expect(screen.getByText(new RegExp(s.t("review.willReplace")))).toBeTruthy(),
    );
  });

  it("focuses the missing code before asking Rust to preview a move", async () => {
    const call = vi.fn(async (method: string) => {
      if (method === "engine/reviewScan") return [{ ...item, code: "", targetExists: false }];
      return { planId: "p1", opId: "rfi.review", steps: [], warnings: [], meta: {} };
    });
    render(
      <ReviewScreen bridge={{ call } as unknown as Bridge} destination={destination} s={s} onBack={vi.fn()} />,
    );
    fireEvent.click(await screen.findByRole("button", { name: s.t("review.put") }));
    expect(screen.queryByRole("button", { name: s.t("action.preview") })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Enter RFI code" }));
    const code = screen.getByRole("textbox");
    expect(code).toHaveFocus();
    expect(call.mock.calls.map(([method]) => method)).toEqual(["engine/reviewScan"]);

    fireEvent.change(code, { target: { value: "AZE-SUN-INT-QMS-RFI-ELE-0001" } });
    fireEvent.click(screen.getByRole("button", { name: s.t("action.preview") }));
    await waitFor(() => expect(call).toHaveBeenCalledWith("engine/reviewPreview", {
      destination,
      decisions: [{ itemId: item.selectionId, action: "put", code: "AZE-SUN-INT-QMS-RFI-ELE-0001" }],
    }));
  });

  it("jumps to the file whose code is missing", async () => {
    const other = { ...item, selectionId: "file-2", name: "b.pdf", code: "" };
    const call = vi.fn(async (method: string) => (method === "engine/reviewScan" ? [item, other] : {}));
    render(
      <ReviewScreen bridge={{ call } as unknown as Bridge} destination={destination} s={s} onBack={vi.fn()} />,
    );
    fireEvent.click(await screen.findByRole("button", { name: /b\.pdf/ }));
    fireEvent.click(screen.getByRole("button", { name: s.t("review.put") }));
    fireEvent.click(screen.getAllByRole("button", { name: /a\.pdf/ })[0]);
    expect(screen.getByRole("textbox")).toHaveValue("A-1");
    fireEvent.click(screen.getByRole("button", { name: s.t("review.enterCode") }));
    const code = screen.getByRole("textbox", { name: s.t("review.codeFor", { name: "b.pdf" }) });
    expect(code).toHaveFocus();
    expect(code).toHaveAttribute("aria-invalid", "true");
  });

  it("shows only the selected page, accepts only PNG data and survives a failure", async () => {
    const other = { ...item, selectionId: "file-2", name: "b.pdf" };
    const late: { resolve?: (value: { image: string }) => void } = {};
    const call = vi.fn((method: string, params?: { itemId?: string }) => {
      if (method === "engine/reviewScan") return Promise.resolve([item, other]);
      if (params?.itemId === "file-1") return new Promise((resolve) => { late.resolve = resolve; });
      return Promise.resolve({ image: "https://example.test/x.png" });
    });
    render(
      <ReviewScreen bridge={{ call } as unknown as Bridge} destination={destination} s={s} onBack={vi.fn()} />,
    );
    await screen.findByText(s.t("review.pageLoading"));
    await waitFor(() => expect(call).toHaveBeenCalledWith("engine/reviewPagePreview", { itemId: "file-1" }));
    fireEvent.click(screen.getByRole("button", { name: /b\.pdf/ }));
    expect(await screen.findByText(s.t("error.review.pageUnavailable"))).toBeVisible();
    late.resolve?.({ image: "data:image/png;base64,AAAA" });
    await Promise.resolve();
    expect(screen.queryByRole("img")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: s.t("review.delete") }));
    expect(screen.getByRole("button", { name: s.t("action.preview") })).toBeEnabled();
  });

  it("shows the error and keeps the result when undo fails", async () => {
    const plan = {
      planId: "p1",
      opId: "rfi.review",
      steps: [{ kind: "move", src: "/in/a.pdf", dst: "/out/a.pdf", noteKey: null, meta: {} }],
      warnings: [],
      meta: {},
    };
    const result = { applied: 1, failed: 0, journalId: "j1", errors: [], meta: {} };
    const call = vi.fn(async (name: string) => {
      if (name === "engine/reviewScan") return [item];
      if (name === "engine/reviewPreview") return plan;
      if (name === "engine/apply") return result;
      if (name === "engine/undo") throw new Error("undo blocked");
      return undefined;
    });
    const bridge = { call } as unknown as Bridge;
    render(
      <ReviewScreen bridge={bridge} destination={destination} s={s} onBack={vi.fn()} />,
    );
    fireEvent.click(await screen.findByRole("button", { name: s.t("review.put") }));
    fireEvent.click(await screen.findByRole("button", { name: s.t("action.preview") }));
    fireEvent.click(await screen.findByRole("button", { name: s.t("action.apply") }));
    fireEvent.click(await screen.findByRole("button", { name: s.t("action.undo") }));
    await waitFor(() => expect(call).toHaveBeenCalledWith("engine/undo", { journalId: "j1" }));
    expect(await screen.findByText(/undo blocked/)).toBeTruthy();
    expect(screen.getByRole("button", { name: s.t("action.undo") })).toBeTruthy();
  });
});
