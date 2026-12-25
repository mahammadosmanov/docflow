import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { makeStrings } from "../i18n";
import type { Bridge } from "../lib/bridge";
import type { SelfTestCheck, SelfTestReport, SelfTestState } from "../types";
import { ReleaseTest } from "./ReleaseTest";

const s = makeStrings("en");

const report = (checks: SelfTestCheck[], over: Partial<SelfTestReport> = {}): SelfTestReport => ({
  schema: 1,
  runId: "run-1",
  version: "2.17.0",
  os: "windows",
  arch: "x86_64",
  startedAt: "2026-12-25T00:00:00Z",
  checks,
  uploaded: true,
  ...over,
});
const good: SelfTestCheck = { id: "settings", status: "passed", millis: 5, detail: "operations=9" };
const bad: SelfTestCheck = { id: "excel", status: "failed", millis: 5, detail: "error.print.excelComFailed" };
const state = (value: SelfTestReport | null, running = false): SelfTestState => ({
  version: "2.17.0",
  running,
  report: value,
});

function bridgeWith(handlers: Record<string, unknown>) {
  const call = vi.fn(async (method: string) => {
    const value = handlers[method];
    return typeof value === "function" ? value() : value;
  });
  return { call, bridge: { call, stop: vi.fn() } as unknown as Bridge };
}

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("ReleaseTest", () => {
  it("asks for one click on an untested version and sends the result itself", async () => {
    const { bridge, call } = bridgeWith({
      "selfTest/status": state(report([good], { version: "2.16.1" })),
      "selfTest/run": { report: report([good], { uploaded: false }), identityImage: null },
      "selfTest/submit": state(report([good])),
    });
    render(<ReleaseTest bridge={bridge} s={s} quiet />);
    expect(await screen.findByText("Version 2.17.0 has not been tested on this computer yet.")).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Start test" }));
    expect(await screen.findByText("Version 2.17.0 passed: 1 checks succeeded.")).toBeVisible();
    expect(screen.getByText("Result sent.")).toBeVisible();
    expect(call).toHaveBeenCalledWith("selfTest/submit", {
      runId: "run-1",
      screen: expect.objectContaining({ imageShown: false, width: window.innerWidth }),
    });
  });

  it("stays out of Home once the version has passed, but not in Settings", async () => {
    const { bridge, call } = bridgeWith({ "selfTest/status": state(report([good])) });
    const { container, rerender } = render(<ReleaseTest bridge={bridge} s={s} quiet />);
    await waitFor(() => expect(call).toHaveBeenCalled());
    expect(container.firstChild).toBeNull();
    rerender(<ReleaseTest bridge={bridge} s={s} />);
    expect(await screen.findByRole("button", { name: "Test again" })).toBeEnabled();
  });

  it("shows failed checks first, with their code, and an unsent result", async () => {
    const { bridge } = bridgeWith({
      "selfTest/status": state(report([good, bad], { uploaded: false })),
    });
    render(<ReleaseTest bridge={bridge} s={s} quiet />);
    expect(await screen.findByText("Version 2.17.0: 1 checks failed, 1 succeeded.")).toBeVisible();
    expect(screen.getByText(/could not be sent yet/)).toBeVisible();
    const items = screen.getAllByRole("listitem");
    expect(items[0]).toHaveTextContent("Opening the files in Excel");
    expect(items[0]).toHaveTextContent("error.print.excelComFailed");
  });

  it("follows a test that was started before this screen opened", async () => {
    vi.useFakeTimers();
    let running = true;
    const { bridge } = bridgeWith({
      "selfTest/status": () => state(running ? null : report([good]), running),
    });
    render(<ReleaseTest bridge={bridge} s={s} />);
    await act(async () => { await vi.advanceTimersByTimeAsync(0); });
    expect(screen.getByRole("button", { name: "Start test" })).toBeDisabled();
    running = false;
    await act(async () => { await vi.advanceTimersByTimeAsync(3_000); });
    expect(screen.getByRole("button", { name: "Test again" })).toBeEnabled();
  });
});
