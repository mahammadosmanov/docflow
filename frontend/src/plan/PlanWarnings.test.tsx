import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it } from "vitest";
import { makeStrings } from "../i18n";
import { PlanWarnings } from "./PlanWarnings";

afterEach(cleanup);

it("keeps duplicate warning rows distinct and stable across filtering", () => {
  const warnings = ["first", "target", "other", "target", "last"].map((subject) => ({
    key: "ui.warnings", subject,
  }));
  render(<PlanWarnings warnings={warnings} focusableCodes={[]} s={makeStrings("en")} />);
  const rows = screen.getAllByRole("listitem");
  fireEvent.change(screen.getByRole("searchbox"), { target: { value: "target" } });
  const filtered = screen.getAllByRole("listitem");
  expect(filtered).toHaveLength(2);
  expect(filtered[0]).toBe(rows[1]);
  expect(filtered[1]).toBe(rows[3]);
});