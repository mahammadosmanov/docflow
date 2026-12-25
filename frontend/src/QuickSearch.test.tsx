import { cleanup, fireEvent, render } from "@testing-library/react";
import { useLayoutEffect } from "react";
import { afterEach, expect, it, vi } from "vitest";
import { makeStrings } from "./i18n";
import { MockBridge } from "./lib/mockBridge";
import { QuickSearch } from "./QuickSearch";

afterEach(cleanup);

function Shell({ onOpenChange }: { onOpenChange: (open: boolean) => void }) {
  // Runs with the first paint, before passive effects.
  useLayoutEffect(() => {
    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
  }, []);
  return (
    <QuickSearch open={false} onOpenChange={onOpenChange} bridge={new MockBridge()} operations={[]} isAdmin={false}
      s={makeStrings("en")} blocked={() => false} navigate={vi.fn()} onGenerate={vi.fn()} />
  );
}

it("answers the shortcut as soon as the screen is shown", () => {
  const onOpenChange = vi.fn();
  render(<Shell onOpenChange={onOpenChange} />);
  expect(onOpenChange).toHaveBeenCalledExactlyOnceWith(true);
});
