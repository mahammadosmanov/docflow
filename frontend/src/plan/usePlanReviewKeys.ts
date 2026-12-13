import { useEffect, useRef } from "react";

function nextIssue(rows: HTMLCollectionOf<HTMLTableRowElement>, current: number) {
  for (let step = 1; step <= rows.length; step++) {
    const row = rows[(current + step) % rows.length];
    if (row.hasAttribute("data-unresolved")) return row;
  }
}

/** Keep single-letter navigation in the table, not in text editors or other panes. */
export function usePlanReviewKeys() {
  const tableRef = useRef<HTMLTableElement>(null);
  const searchRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      const table = tableRef.current;
      const target = event.target;
      if (!table || !(target instanceof Element) || event.defaultPrevented ||
          event.isComposing || event.shiftKey ||
          target.closest('[contenteditable], dialog, [role="dialog"], input:not([type="checkbox"]), select, textarea')) return;

      const key = event.key.toLowerCase();
      if (event.ctrlKey || event.metaKey) {
        if (key === "f" && !event.altKey && (target === document.body ||
            table.closest(".editor-card")?.contains(target))) {
          event.preventDefault();
          searchRef.current?.focus();
          searchRef.current?.select();
        }
        return;
      }

      // Multi-select uses its existing checkbox as the focus stop, never a second tab stop.
      if (!table.contains(target) || !target.matches("tbody tr, tbody .selection-column input")) return;
      const jump = event.altKey && key === "arrowdown";
      if (!jump && (event.altKey || (key !== "j" && key !== "k"))) return;
      const rows = table.tBodies[0].rows;
      const current = target.closest<HTMLTableRowElement>("tr")!.sectionRowIndex;
      const row = jump ? nextIssue(rows, current) : rows[current + (key === "k" ? -1 : 1)];
      if (!row) return;
      event.preventDefault();
      const checkbox = row.querySelector<HTMLInputElement>(".selection-column input");
      (checkbox ?? row).focus();
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  return { tableRef, searchRef };
}
