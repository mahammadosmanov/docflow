import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";

import { makeStrings } from "../i18n";
import { CoverCropStrip } from "./CoverCropStrip";

const s = makeStrings("en");
const PNG =
  "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";

afterEach(cleanup);

describe("CoverCropStrip", () => {
  it("shows one small crop per row with a valid PNG", () => {
    render(
      <CoverCropStrip
        s={s}
        rows={[
          { _rowId: "a", code: "AZE-SUN-INT-QMS-RFI-PRC-0096", coverCrop: PNG },
          { _rowId: "b", code: "AZE-SUN-INT-QMS-RFI-ELE-0069", coverCrop: null },
        ]}
      />,
    );
    expect(screen.getAllByRole("img")).toHaveLength(1);
    expect(screen.getByText("AZE-SUN-INT-QMS-RFI-PRC-0096")).not.toBeNull();
    expect(screen.getByText("ELE-0069")).toBeVisible();
  });

  it("rejects non-PNG sources and says that every crop is missing", () => {
    render(
      <CoverCropStrip
        s={s}
        rows={[
          { _rowId: "a", code: "AZE-SUN-INT-QMS-RFI-CIV-0001", coverCrop: "https://example.test/x.png" },
          { _rowId: "b", code: "AZE-SUN-INT-QMS-RFI-CIV-0002", coverCrop: null },
        ]}
      />,
    );
    expect(screen.queryByRole("img")).toBeNull();
    expect(screen.getByText(/No picture of the RFI No\. cell for 2/)).toBeVisible();
    expect(screen.getByText("CIV-0001, CIV-0002")).toBeVisible();
  });

  it("renders nothing for rows that never had a second read", () => {
    const { container } = render(<CoverCropStrip s={s} rows={[{ _rowId: "a", code: "X" }]} />);
    expect(container.firstChild).toBeNull();
  });
});
