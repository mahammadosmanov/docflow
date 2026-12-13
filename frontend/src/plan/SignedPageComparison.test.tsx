import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { makeStrings } from "../i18n";
import { SignedPageComparison } from "./SignedPageComparison";

afterEach(cleanup);

it("loads an omitted signed-page comparison using only the plan and candidate identities", async () => {
  const row = {
    _rowId: "signed-row-21",
    code: "CIV-0021",
    archiveFile: "archive-choice-21",
  };
  const image = "data:image/png;base64,iVBORw0KGgo=";
  const loadComparison = vi.fn(async () => ({ archive: image, signed: image }));
  render(
    <SignedPageComparison
      plan={{
        planId: "signed-plan",
        opId: "rfi.stage_signed_first_pages",
        steps: [],
        warnings: [],
        meta: { pageComparisonOnDemand: true, pagePreviewOmitted: 1 },
      }}
      editorRows={[row]}
      focusCode=""
      s={makeStrings("en")}
      loadComparison={loadComparison}
    />,
  );

  const comparison = within(
    screen.getByRole("region", { name: "First-page comparison" }),
  );
  fireEvent.click(
    comparison.getByRole("button", { name: "Load page comparison" }),
  );
  expect(loadComparison).toHaveBeenCalledExactlyOnceWith(
    "signed-plan",
    "signed-row-21",
    "archive-choice-21",
  );
  expect(await comparison.findAllByRole("img")).toHaveLength(2);
});

const image = "data:image/png;base64,iVBORw0KGgo=";
const rows = ["A", "B", "C"].map((code) => ({
  _rowId: code,
  code,
  archiveFile: code,
}));
const plan = {
  planId: "signed-plan",
  opId: "rfi.stage_signed_first_pages",
  steps: [],
  warnings: [],
  meta: { pageComparisonOnDemand: true },
};
const props = { plan, editorRows: rows, focusCode: "", s: makeStrings("en") };

it("stops after both signed images fail and retries only on image or row changes", async () => {
  const fetched = "data:image/png;base64,iVBORw0KGgoA";
  const loadComparison = vi.fn(async () => ({ archive: image, signed: fetched }));
  const comparison = (signed: string) => (
    <SignedPageComparison
      {...props}
      plan={{ ...plan, meta: { ...plan.meta, pageComparisons: { A: { signed } } } }}
      loadComparison={loadComparison}
    />
  );
  const signed = () => screen.queryByRole("img", { name: "New signed page for A" });
  const view = render(comparison(image));
  fireEvent.error(signed()!);
  fireEvent.click(screen.getByRole("button", { name: "Load page comparison" }));
  await screen.findByRole("img", { name: "Current archived first page for A" });
  expect(signed()).toHaveAttribute("src", fetched);
  fireEvent.error(signed()!);
  view.rerender(comparison(image));
  expect(signed()).toBeNull();
  expect(screen.getByText(props.s.t("rfi.signed.previewUnavailable"))).toBeVisible();
  expect(loadComparison).toHaveBeenCalledTimes(1);
  view.rerender(comparison("data:image/png;base64,iVBORw0KGgoB"));
  expect(signed()).toBeVisible();
  view.rerender(comparison(image));
  expect(signed()).toHaveAttribute("src", image);
  fireEvent.error(signed()!);
  fireEvent.click(screen.getByRole("button", { name: "Next RFI" }));
  fireEvent.click(screen.getByRole("button", { name: "Previous RFI" }));
  expect(signed()).toHaveAttribute("src", image);
});

it("lets another choice load immediately and ignores late results", async () => {
  let finish!: (images: { archive: string; signed: string }) => void;
  const pending = new Promise<{ archive: string; signed: string }>(
    (resolve) => {
      finish = resolve;
    },
  );
  const loadComparison = vi
    .fn()
    .mockReturnValueOnce(pending)
    .mockResolvedValue({ archive: image, signed: null });
  const view = render(
    <SignedPageComparison {...props} loadComparison={loadComparison} />,
  );
  const load = () =>
    screen.getByRole("button", { name: "Load page comparison" });
  fireEvent.click(load());
  view.rerender(
    <SignedPageComparison
      {...props}
      editorRows={[{ ...rows[0], archiveFile: "other" }]}
      loadComparison={loadComparison}
    />,
  );
  expect(load()).toBeEnabled();
  fireEvent.click(load());
  await screen.findByRole("img");
  await act(async () => finish({ archive: image, signed: image }));
  expect(screen.getByRole("img")).toHaveAttribute("src", image);
});

it("jumps to missing archive choices without skipping rows that lack previews or including excluded rows", () => {
  const editorRows = [
    rows[0],
    { ...rows[1], enabled: false, archiveFile: "" },
    { ...rows[2], archiveFile: "" },
  ];
  render(
    <SignedPageComparison
      {...props}
      editorRows={editorRows}
      plan={{ ...plan, meta: { pageComparisons: { A: { signed: image } } } }}
    />,
  );
  fireEvent.click(
    screen.getByRole("button", {
      name: props.s.t("review.compare.nextUnresolved"),
    }),
  );
  expect(screen.getByRole("combobox")).toHaveValue("C");
  expect(
    screen.getByText(props.s.t("rfi.signed.previewChooseArchive")),
  ).toBeVisible();
  expect(
    screen.getByText(props.s.t("rfi.signed.previewUnavailable")),
  ).toBeVisible();
  expect(screen.queryByRole("img")).toBeNull();
});

it("keeps zoom and scroll across side switches, missing evidence and keyboard navigation", () => {
  const pageComparisons = {
    A: { archives: { A: image }, signed: image },
    C: { signed: image },
  };
  render(
    <SignedPageComparison
      {...props}
      plan={{ ...plan, meta: { pageComparisons } }}
    />,
  );
  fireEvent.click(
    screen.getByRole("button", { name: /Current archived.*Enlarge/ }),
  );
  const dialog = within(screen.getByRole("dialog"));
  fireEvent.click(
    dialog.getByRole("button", { name: props.s.t("review.compare.zoomIn") }),
  );
  const viewport = dialog.getByRole("region");
  fireEvent.load(dialog.getByRole("img"));
  viewport.focus();
  fireEvent.scroll(viewport, { target: { scrollTop: 180, scrollLeft: 45 } });
  fireEvent.click(dialog.getByRole("button", { name: "New signed page" }));
  expect(dialog.getByRole("img")).toHaveAccessibleName("New signed page for A");
  fireEvent.keyDown(viewport, { key: "ArrowRight", altKey: true });
  expect(dialog.queryByRole("img")).toBeNull();
  expect(
    dialog.getByText(props.s.t("rfi.signed.previewUnavailable")),
  ).toBeVisible();
  viewport.scrollLeft = viewport.scrollTop = 0;
  fireEvent.scroll(viewport);
  fireEvent.keyDown(viewport, { key: "ArrowRight", altKey: true });
  const page = dialog.getByRole("img", { name: "New signed page for C" });
  fireEvent.load(page);
  expect(page).toHaveStyle({ width: "125%" });
  expect(viewport).toHaveFocus();
  expect(viewport.scrollTop).toBe(180);
  expect(viewport.scrollLeft).toBe(45);
  fireEvent.keyDown(viewport, { key: "Escape" });
  expect(screen.queryByRole("dialog")).toBeNull();
});

it("marks an undecodable preview unavailable only for the affected row and side", () => {
  const pageComparisons = {
    A: { archives: { A: image }, signed: image },
    B: { signed: image },
  };
  render(
    <SignedPageComparison
      {...props}
      plan={{ ...plan, meta: { pageComparisons } }}
    />,
  );
  fireEvent.error(screen.getByRole("img", { name: "New signed page for A" }));
  expect(
    screen.getByText(props.s.t("rfi.signed.previewUnavailable")),
  ).toBeVisible();
  expect(screen.getByRole("img")).toHaveAccessibleName(
    "Current archived first page for A",
  );
  fireEvent.click(screen.getByRole("button", { name: "Next RFI" }));
  expect(screen.getByRole("img")).toHaveAccessibleName("New signed page for B");
});

it("returns focus to row navigation if the original preview disappeared", () => {
  const pageComparisons = { A: { signed: image } };
  render(
    <SignedPageComparison
      {...props}
      plan={{ ...plan, meta: { pageComparisons } }}
    />,
  );
  const opener = screen.getByRole("button", {
    name: /New signed page.*Enlarge/,
  });
  opener.focus();
  fireEvent.click(opener);
  const dialog = within(screen.getByRole("dialog"));
  fireEvent.click(dialog.getByRole("button", { name: "Next RFI" }));
  fireEvent.click(dialog.getByRole("button", { name: "Close" }));
  expect(screen.getByRole("combobox")).toHaveFocus();
});
