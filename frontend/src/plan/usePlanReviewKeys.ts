import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";

const PAGE_SIZE = 50;

function nextIssue(indices: number[], unresolved: ReadonlySet<number>, current: number) {
  for (let step = 1; step <= indices.length; step++) {
    const position = (current + step) % indices.length;
    if (unresolved.has(indices[position])) return position;
  }
}

function focusRow(table: HTMLTableElement, offset: number, edit = false) {
  const row = table.tBodies[0].rows[offset];
  if (!row) return false;
  const input = edit ? row.querySelector<HTMLInputElement>("input[name]:enabled") : null;
  const checkbox = row.querySelector<HTMLInputElement>(".selection-column input");
  const target = input ?? checkbox ?? row;
  target.focus();
  return document.activeElement === target;
}

/** Keep single-letter navigation in the table, not in text editors or other panes. */
export function usePlanReviewKeys(
  indices: number[], unresolved: ReadonlySet<number>, editingIndex: number | null,
  setEditingIndex: (index: number | null) => void, reviewOnly: boolean,
) {
  const pendingFocus = useRef<{ position: number; edit: boolean } | null>(null);
  const currentIndex = useRef<number | null>(null);
  const tableRef = useRef<HTMLTableElement>(null);
  const searchRef = useRef<HTMLInputElement>(null);
  const [requestedPage, requestPage] = useState(0);
  const setPage = useCallback((destination: number) => {
    setEditingIndex(null);
    requestPage(destination);
  }, [setEditingIndex]);
  const pages = Math.max(1, Math.ceil(indices.length / PAGE_SIZE));
  // Resolving the final issue can expand Review to All mid-keystroke.
  const editingPosition = editingIndex === null ? -1 : indices.indexOf(editingIndex);
  const page = editingPosition >= 0
    ? Math.floor(editingPosition / PAGE_SIZE)
    : Math.min(requestedPage, pages - 1);
  const start = page * PAGE_SIZE;
  const pageRows = indices.slice(start, start + PAGE_SIZE);

  const releasedPosition = reviewOnly && editingIndex !== null && !unresolved.has(editingIndex)
    ? editingPosition : -1;
  const followPosition = useCallback((position: number, edit = false) => {
    if (releasedPosition >= 0 && position > releasedPosition) position--;
    const destination = Math.floor(position / PAGE_SIZE);
    if (destination === page && releasedPosition < 0) return false;
    pendingFocus.current = { position, edit };
    setPage(destination);
    return true;
  }, [page, releasedPosition, setPage]);

  useLayoutEffect(() => {
    if (requestedPage !== page) requestPage(page);
  }, [requestedPage, page]);

  const previousStart = useRef(start);
  useLayoutEffect(() => {
    const table = tableRef.current;
    if (!table) return;
    // Releasing a resolved pin can bring the next page's first row onto this page.
    if (previousStart.current === start && pendingFocus.current === null) return;
    previousStart.current = start;
    const scroll = table.closest(".editor-scroll");
    if (pendingFocus.current === null && table.contains(document.activeElement)) {
      document.activeElement?.scrollIntoView?.({ block: "nearest" });
    } else if (scroll) scroll.scrollTop = 0;
    if (pendingFocus.current !== null) {
      const { position, edit } = pendingFocus.current;
      pendingFocus.current = null;
      if (focusRow(table, position - start, edit)) currentIndex.current = indices[position];
    }
  });

  useEffect(() => {
    const table = tableRef.current;
    const onFocusIn = (event: FocusEvent) => {
      if (!(event.target instanceof Element)) return;
      const row = event.target.closest<HTMLTableRowElement>("tbody tr");
      if (row && table?.contains(row)) currentIndex.current = indices[start + row.sectionRowIndex] ?? null;
    };
    table?.addEventListener("focusin", onFocusIn);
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
      const current = start + target.closest<HTMLTableRowElement>("tr")!.sectionRowIndex;
      const next = jump ? nextIssue(indices, unresolved, current) : current + (key === "k" ? -1 : 1);
      if (next === undefined || next < 0 || next >= indices.length) return;
      event.preventDefault();
      if (!followPosition(next)) focusRow(table, next - start);
    }
    window.addEventListener("keydown", onKeyDown);
    return () => {
      table?.removeEventListener("focusin", onFocusIn);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [indices, unresolved, start, followPosition]);

  const jumpToRow = useCallback((index: number) => {
    const position = indices.indexOf(index);
    const table = tableRef.current;
    if (!table || position < 0 || position === releasedPosition) return false;
    return followPosition(position, true) || focusRow(table, position - start, true);
  }, [indices, followPosition, start, releasedPosition]);

  const jumpNextIssue = useCallback(() => {
    const current = currentIndex.current === null ? -1 : indices.indexOf(currentIndex.current);
    const position = nextIssue(indices, unresolved, current);
    return position === undefined ? false : jumpToRow(indices[position]);
  }, [indices, unresolved, jumpToRow]);

  return { tableRef, searchRef, pageRows, page, pages, setPage, followPosition, jumpToRow, jumpNextIssue, currentIndex };
}
