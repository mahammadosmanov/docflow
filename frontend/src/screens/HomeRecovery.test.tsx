import { fireEvent, render, screen } from "@testing-library/react";
import { expect, it } from "vitest";
import { App } from "../App";
import { makeStrings } from "../i18n";
import { interceptMockBridge, registerAppTestCleanup, signIn } from "../test/appTestSupport";
import type { RecoveryPayload } from "../types";

registerAppTestCleanup();
const t = (key: string, values?: Record<string, number>) => makeStrings("tr").t(key, values);
const recovery: RecoveryPayload = {
  journals: [
    { journalId: "private-id", disposition: "outcome_unknown", locator: "journal:private-id;root:0;leaf:private.xlsx" },
    { journalId: "safe-id", disposition: "no_effect" },
  ],
  printQueue: {
    queueId: "private-queue", status: "paused", counts: { uncertain: 2, pending: 1, completed: 4 },
    resumable: 3, fileCount: 7, createdAt: "", updatedAt: "",
  },
};

it("shows only counts on Home and opens recovery without replaying work", async () => {
  const call = interceptMockBridge((method) => ({ handled: method === "recovery/list", value: recovery }));
  render(<App />);
  await signIn();
  expect(await screen.findByText(t("review.home.journals", { count: 2, unknown: 1 }))).toBeVisible();
  expect(screen.getByText(t("review.home.print", { count: 3, unknown: 2 }))).toBeVisible();
  expect(document.body.textContent).not.toContain("private");
  fireEvent.click(screen.getByRole("button", { name: t("review.home.open") }));
  expect(await screen.findByText("private-id")).toBeVisible();
  expect(call.mock.calls.filter(([method]) => method.startsWith("engine/"))).toEqual([]);
});

it("keeps errors private and retries the status check without clearing a search", async () => {
  let fail = true;
  interceptMockBridge((method) => {
    if (method !== "recovery/list") return { handled: false };
    return { handled: true, value: fail ? Promise.reject(new Error("/private/file")) : recovery };
  });
  render(<App />);
  await signIn();
  expect(await screen.findByText(t("review.home.unavailable"))).toBeVisible();
  expect(document.body.textContent).not.toContain("private");
  const search = screen.getByLabelText(t("ops.search.placeholder"));
  fireEvent.change(search, { target: { value: "rfi" } });
  fail = false;
  fireEvent.click(screen.getByRole("button", { name: t("action.retry") }));
  expect(await screen.findByText(t("review.home.open"))).toBeVisible();
  expect(search).toHaveValue("rfi");
});

it("shows the journal locator and warns about duplicates before print navigation", async () => {
  const call = interceptMockBridge((method) => ({ handled: method === "recovery/list", value: recovery }));
  render(<App />);
  await signIn();
  fireEvent.click(await screen.findByRole("button", { name: t("review.home.open") }));
  expect(await screen.findByText("journal:private-id;root:0;leaf:private.xlsx")).toBeVisible();
  expect(screen.getByText(t("review.home.verifyFiles"))).toBeVisible();
  expect(screen.getByText(t("review.home.verifyPrint"))).toBeVisible();
  expect(screen.queryByText(t("print.resume.review"))).not.toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: t("review.home.openPrint") }));
  expect(call.mock.calls.map(([method]) => method)).not.toContain("engine/printQueueResume");
});

it("removes stale restore controls when the check after undo fails; retry only reads", async () => {
  let restored = false;
  let unavailable = true;
  const call = interceptMockBridge((method) => {
    if (method === "engine/undo") {
      restored = true;
      return { handled: true, value: { failed: 0, meta: { effectState: "committed" } } };
    }
    if (method !== "recovery/list") return { handled: false };
    if (restored && unavailable) return { handled: true, value: Promise.reject(new Error("offline")) };
    return { handled: true, value: {
      journals: restored ? [] : [{ ...recovery.journals[0], restoreOriginalAvailable: true }],
      printQueue: null,
    } };
  });
  render(<App />);
  await signIn();
  fireEvent.click(await screen.findByRole("button", { name: t("review.home.open") }));
  fireEvent.click(await screen.findByText(t("recovery.restoreOriginal")));
  expect(await screen.findByText(t("review.home.unavailable"))).toBeVisible();
  expect(screen.queryByText(t("recovery.restoreOriginal"))).not.toBeInTheDocument();
  unavailable = false;
  fireEvent.click(screen.getByRole("button", { name: t("action.retry") }));
  expect(await screen.findByText(t("recovery.empty"))).toBeVisible();
  expect(call.mock.calls.filter(([method]) => method === "engine/undo")).toHaveLength(1);
});

it.each(["unknown", "rejected"])("keeps an uncertain restore visible with an empty list (%s)", async (outcome) => {
  let attempted = false;
  const call = interceptMockBridge((method) => {
    if (method === "engine/undo") {
      attempted = true;
      if (outcome === "rejected") return { handled: true, value: Promise.reject(new Error("disconnected")) };
      return { handled: true, value: { failed: 0, meta: { effectState: "outcome_unknown" } } };
    }
    return { handled: method === "recovery/list", value: {
      journals: attempted ? [] : [{ ...recovery.journals[0], restoreOriginalAvailable: true }],
      printQueue: null,
    } };
  });
  render(<App />);
  await signIn();
  fireEvent.click(await screen.findByRole("button", { name: t("review.home.open") }));
  fireEvent.click(await screen.findByText(t("recovery.restoreOriginal")));
  const alert = await screen.findByRole("alert");
  expect(alert).toHaveTextContent(t("review.home.verifyFiles"));
  expect(alert).toHaveTextContent("private-id");
  expect(screen.queryByText(t("recovery.empty"))).not.toBeInTheDocument();
  expect(call.mock.calls.filter(([method]) => method === "engine/undo")).toHaveLength(1);
});
