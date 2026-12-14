import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { MockBridge } from "../lib/mockBridge";
import { PdfInspector } from "./PdfInspector";

const s = {
  locale: "en" as const,
  t: (key: string, values?: Record<string, string | number>) =>
    values ? `${key}: ${Object.values(values).join(" · ")}` : key,
};
afterEach(cleanup);

it("uses opaque selection and shows page metadata and range validation", async () => {
  const bridge = new MockBridge();
  const call = vi.spyOn(bridge, "call");
  render(<PdfInspector bridge={bridge} s={s} />);

  fireEvent.click(screen.getByRole("button", { name: "pdfInspector.choose" }));
  await screen.findByText("pdfInspector.pages: 12");
  expect(call).toHaveBeenNthCalledWith(1, "paths/select", {
    opId: "pdf.inspect",
    paramName: "source",
  });
  expect(call).toHaveBeenNthCalledWith(2, "pdf/inspect", {
    selectionId: "demo-selection-source-0",
    range: "",
  });
  expect(screen.getByText("pdfInspector.rotation: 1 · 90")).toBeInTheDocument();

  fireEvent.change(screen.getByRole("textbox", { name: "pdfInspector.range" }), {
    target: { value: "1-3, 5" },
  });
  fireEvent.click(screen.getByRole("button", { name: "pdfInspector.inspect" }));
  await screen.findByText("pdfInspector.rangeValid: 4");
  expect(call).toHaveBeenLastCalledWith("pdf/inspect", {
    selectionId: "demo-selection-source-0",
    range: "1-3, 5",
  });
});

it("clears prior metadata and reports encrypted PDFs as unavailable", async () => {
  const bridge = new MockBridge();
  const call = vi.spyOn(bridge, "call");
  render(<PdfInspector bridge={bridge} s={s} />);
  fireEvent.click(screen.getByRole("button", { name: "pdfInspector.choose" }));
  await screen.findByText("pdfInspector.pages: 12");
  call.mockResolvedValueOnce([{ selectionId: "encrypted", displayPath: "/private/secret.pdf", name: "secret.pdf" }]);
  call.mockResolvedValueOnce({
    pageCount: 0,
    encrypted: true,
    pages: [],
    truncated: false,
    selectedCount: null,
    rangeValid: null,
  });
  fireEvent.click(screen.getByRole("button", { name: "pdfInspector.choose" }));
  await screen.findByText("pdfInspector.encrypted");
  expect(screen.queryByText("pdfInspector.pages: 12")).toBeNull();
  expect(screen.queryByText(/secret\.pdf/)).toBeNull();
});

it("shows invalid ranges and limits rotation details to 100 pages", async () => {
  const bridge = new MockBridge();
  const call = vi.spyOn(bridge, "call");
  render(<PdfInspector bridge={bridge} s={s} />);
  fireEvent.click(screen.getByRole("button", { name: "pdfInspector.choose" }));
  await screen.findByText("pdfInspector.pages: 12");
  call.mockResolvedValueOnce({
    pageCount: 120,
    encrypted: false,
    pages: Array.from({ length: 120 }, (_, index) => ({ number: index + 1, rotation: 0 })),
    truncated: false,
    selectedCount: null,
    rangeValid: false,
  });
  fireEvent.change(screen.getByRole("textbox", { name: "pdfInspector.range" }), {
    target: { value: "999" },
  });
  fireEvent.click(screen.getByRole("button", { name: "pdfInspector.inspect" }));
  await screen.findByText("pdfInspector.rangeInvalid");
  expect(screen.getByText("pdfInspector.truncated: 100")).toBeInTheDocument();
  expect(screen.getAllByText("pdfInspector.rotation: 1 · 0")).toHaveLength(1);
  expect(screen.getAllByRole("listitem")).toHaveLength(100);
});
