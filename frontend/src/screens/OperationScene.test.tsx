import { cleanup, render } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { makeStrings } from "../i18n";
import { demoOperationList } from "../lib/mockFixtures";
import { OperationScene } from "./OperationScene";

afterEach(cleanup);
const s = makeStrings("en");
const scan = "rfi.process_scans_fast_covers";
const faces = (ui: React.ReactElement) => {
  const { container, unmount } = render(ui);
  const count = container.querySelectorAll("polygon").length;
  unmount();
  return count;
};

describe("OperationScene", () => {
  it("never shows output while a preview is only reading", () => {
    const idle = faces(<OperationScene operationId={scan} mode="idle" s={s} />);
    expect(faces(<OperationScene operationId={scan} mode="reading" fraction={1} s={s} />)).toBe(idle);
  });

  it("follows the reported progress while applying", () => {
    const at = (fraction: number) =>
      faces(<OperationScene operationId={scan} mode="applying" fraction={fraction} s={s} />);
    expect(at(0.5)).toBe(at(0) + 3);
    expect(at(1)).toBe(faces(<OperationScene operationId={scan} mode="done" s={s} />));
  });

  it("shows the chosen scan target", () => {
    const { container } = render(
      <OperationScene operationId={scan} mode="idle" s={s} values={{ organize_into_rfi_folders: false }} />,
    );
    expect(container).toHaveTextContent(s.t("scene.folder"));
    expect(container).not.toHaveTextContent("PRC");
  });

  it("is hidden from assistive technology and optional for unknown operations", () => {
    const { container, rerender } = render(<OperationScene operationId={scan} mode="idle" s={s} />);
    expect(container.firstElementChild).toHaveAttribute("aria-hidden", "true");
    rerender(<OperationScene operationId="retired.operation" mode="idle" s={s} />);
    expect(container).toBeEmptyDOMElement();
  });

  it("covers every offered operation", () => {
    for (const operation of demoOperationList) {
      expect(faces(<OperationScene operationId={operation.id} mode="idle" s={s} />), operation.id).toBeGreaterThan(0);
    }
  });
});
