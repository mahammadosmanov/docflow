import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { MockBridge } from "../lib/mockBridge";
import { RfiDashboard } from "./RfiDashboard";
import { useRfiEvidence } from "./useRfiEvidence";

const s = { locale: "en" as const, t: (key: string) => key };
const Screen = ({ bridge }: { bridge: MockBridge }) => (
  <RfiDashboard evidence={useRfiEvidence(bridge)} s={s} onBack={vi.fn()} />
);
afterEach(cleanup);

it("only scans an approved selection and filters the snapshot locally", async () => {
  const bridge = new MockBridge();
  const call = vi.spyOn(bridge, "call");
  render(<Screen bridge={bridge} />);
  expect(call).not.toHaveBeenCalled();
  fireEvent.click(screen.getByText("dashboard.choose"));
  await screen.findByText("AZE-SUN-INT-QMS-RFI-CIV-0123");
  expect(call.mock.calls).toEqual([
    ["paths/select", { opId: "rfi.dashboard", paramName: "root" }],
    ["rfi/dashboard", { selectionId: "demo-selection-root-0" }],
  ]);
  expect(screen.getByText("AZE-SUN-INT-QMS-RFI-MEC-0001")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("checkbox"));
  expect(screen.queryByText("AZE-SUN-INT-QMS-RFI-MEC-0001")).toBeNull();
  expect(screen.getByText("dashboard.conflict")).toBeInTheDocument();
  expect(screen.getAllByText("dashboard.unknown").length).toBeGreaterThan(0);
  fireEvent.change(screen.getByRole("searchbox"), { target: { value: "mec" } });
  expect(screen.getByText("dashboard.empty")).toBeInTheDocument();
  expect(call).toHaveBeenCalledTimes(2);
});

it("does not scan when the picker is dismissed", async () => {
  const bridge = new MockBridge();
  const call = vi.spyOn(bridge,"call").mockResolvedValueOnce([]);
  render(<Screen bridge={bridge} />);
  fireEvent.click(screen.getByText("dashboard.choose"));
  await screen.findByRole("button", { name: "dashboard.choose" });
  expect(call).toHaveBeenCalledTimes(1);
});
