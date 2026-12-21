import {
  AdjustableDataRegion,
} from "../components/AdjustableDataRegion";
import {
  Eye,
  EyeOff,
  TableProperties,
} from "lucide-react";
import {
  useEffect,
  useId,
  useMemo,
  useState,
} from "react";
import {
  Button,
} from "../components/ui";
import {
  type Strings,
} from "../i18n";
import {
  type EditorMetadata,
} from "../types";
import { PlanCell } from "./PlanCell";
import { PlanFilterBar } from "./PlanFilterBar";
import { usePlanReviewKeys } from "./usePlanReviewKeys";
import { usePlanSelection } from "./usePlanSelection";
import { useEditorColumnWidths } from "./useEditorColumnWidths";
import { PlanSelectionBar } from "./PlanSelectionBar";
import { PlanBulkFields } from "./PlanBulkFields";
import { PlanTableHead } from "./PlanTableHead";
import { PlanRowActions } from "./PlanRowActions";
import {
  type EditorColumn,
  editorChoiceLabel,
  displayEditorValue,
  applyEditorValue,
  choicesForRow,
  filterRowIndices,
  needsPlanReview,
  isPlanEditorReady,
  type PlanRowFilter,
  duplicateRowAt,
  moveRowAt,
  removeRowAt,
  isRfiCodeCandidate,
} from "./editorRules";

export * from "./editorRules";

function reviewCode(row: Record<string, unknown>) {
  if (row.disposition !== "rfi.followUp.disposition.manualReview" || typeof row.rfiNo !== "string") return;
  // Only a single, exact identifier. Follow Up reserves numbers >= 2000 for placeholders.
  return /^(?:AZE-SUN-INT-QMS-RFI-)?((?:CIV|MEC|ELE|PRC)-[01][0-9]{3})$/.exec(row.rfiNo)?.[1];
}

export function EditablePlanTable({
  editor,
  rows,
  s,
  onChange,
  onRegisterJump,
  onAddFollowUpException,
  addedFollowUpExceptionCodes,
  exceptionBusy,
}: {
  editor: EditorMetadata;
  rows: Record<string, unknown>[];
  s: Strings;
  onChange: (rows: Record<string, unknown>[]) => void;
  onRegisterJump?: (jumpToRow: (index: number) => boolean) => void;
  onAddFollowUpException?: (code: string) => void;
  addedFollowUpExceptionCodes?: ReadonlySet<string>;
  exceptionBusy?: boolean;
}) {
  const columns = Array.isArray(editor.columns)
    ? (editor.columns as EditorColumn[])
    : [];
  const headerId = useId();
  const shortcutsId = useId();

  const { columnWidth, setColumnWidth } = useEditorColumnWidths(editor);
  const groupField = String(editor.groupField ?? "rfiNo");
  const autocomplete =
    editor.autocomplete && typeof editor.autocomplete === "object"
      ? (editor.autocomplete as Record<string, unknown>)
      : {};
  const choiceLabels =
    editor.choiceLabels && typeof editor.choiceLabels === "object"
      ? (editor.choiceLabels as Record<string, unknown>)
      : {};
  const fieldOrigins = editor.fieldOrigins as
    | Record<string, Record<string, { value: string; labelKey: string }>>
    | undefined;
  const [detailsVisible, setDetailsVisible] = useState(
    editor.detailsDefaultVisible === true,
  );
  const bulkColumns = columns.filter(
    (column) =>
      column.bulk !== false &&
      column.kind !== "readonly" &&
      (!column.detail || detailsVisible),
  );
  const [bulkField, setBulkField] = useState(bulkColumns[0]?.key ?? "");
  const [bulkValue, setBulkValue] = useState("");
  const visibleColumns = columns.filter(
    (column) => !column.detail || detailsVisible,
  );
  const hasRowActions =
    editor.reorderable === true || editor.duplicateEnabled === true;
  const tableWidth =
    (editor.selectionEnabled === true ? 52 : 0) +
    visibleColumns.reduce((total, column) => total + columnWidth(column), 0) +
    (hasRowActions ? 132 : 0);

  const { groupCounts, scanCodeCounts } = useMemo(() => {
    const groupCounts = new Map<unknown, number>();
    const scanCodeCounts = new Map<unknown, number>();
    for (const row of rows) {
      if (editor.selectionEnabled === true || hasRowActions) {
        const group = row[groupField];
        groupCounts.set(group, (groupCounts.get(group) ?? 0) + 1);
      }
      if (editor.kind === "rfiScan") {
        scanCodeCounts.set(row.code, (scanCodeCounts.get(row.code) ?? 0) + 1);
      }
    }
    return { groupCounts, scanCodeCounts };
  }, [rows, groupField, editor.kind, editor.selectionEnabled, hasRowActions]);

  const [searchTerm, setSearchTerm] = useState("");
  const unresolved = useMemo(() => {
    const indices = new Set<number>();
    rows.forEach((row, index) => {
      if (
        needsPlanReview(row) ||
        !isPlanEditorReady(editor, [row]) ||
        (scanCodeCounts.get(row.code) ?? 0) > 1
      ) {
        indices.add(index);
      }
    });
    return indices;
  }, [rows, editor, scanCodeCounts]);
  const [chosenFilter, setFilterMode] = useState<PlanRowFilter | null>(() =>
    unresolved.size > 0 && unresolved.size < rows.length ? null : "all",
  );
  const filterMode = chosenFilter ?? (unresolved.size ? "review" : "all");
  // A partial correction may already pass validation. Do not unmount its input.
  const [editingIndex, setEditingIndex] = useState<number | null>(null);

  const normalizedSearch = searchTerm.trim().toLowerCase();
  const filteredRowIndices = useMemo(
    () => filterRowIndices(
      rows, filterMode, normalizedSearch,
      (index) => unresolved.has(index) || index === editingIndex,
    ),
    [rows, filterMode, normalizedSearch, unresolved, editingIndex],
  );
  const {
    rowId,
    selectedIds,
    selectedRows,
    selectAll,
    selectNone,
    toggleRow,
    selectGroup,
  } = usePlanSelection({ rows, groupField, filteredRowIndices });

  useEffect(() => {
    if (bulkColumns.some((column) => column.key === bulkField)) return;
    setBulkField(bulkColumns[0]?.key ?? "");
    setBulkValue("");
  }, [bulkField, bulkColumns]);

  const choiceLabel = (field: string, value: string, column?: EditorColumn) =>
    editorChoiceLabel(choiceLabels, s, field, value, column);

  const choicesFor = (column: EditorColumn, row: Record<string, unknown>) =>
    choicesForRow(editor, column, row);

  const applyValue = (
    row: Record<string, unknown>,
    key: string,
    value: string | boolean,
  ) => applyEditorValue(editor, row, key, value);

  const update = (index: number, key: string, value: string | boolean) => {
    const next = rows.map((row) => ({ ...row }));
    if (filterMode === "review") setEditingIndex(index);
    applyValue(next[index], key, value);
    onChange(next);
  };

  const applyBulk = () => {
    if (!bulkField || !selectedIds.size) return;
    const nextValue: string | boolean =
      bulkColumns.find((column) => column.key === bulkField)?.kind === "bool"
        ? bulkValue === "true"
        : bulkValue;
    const next = rows.map((row, index) => {
      const clone = { ...row };
      if (selectedIds.has(rowId(row, index))) {
        applyValue(clone, bulkField, nextValue);
      }
      return clone;
    });
    onChange(next);
  };

  const duplicate = (index: number) =>
    onChange(duplicateRowAt(rows, index, groupField));

  const remove = (index: number) => {
    const next = removeRowAt(rows, index, groupField);
    if (next) onChange(next);
  };

  const { tableRef, searchRef, pageRows, page, pages, setPage, followPosition, jumpToRow, jumpNextIssue } =
    usePlanReviewKeys(filteredRowIndices, unresolved, editingIndex, setEditingIndex, filterMode === "review");
  useEffect(() => onRegisterJump?.(jumpToRow), [onRegisterJump, jumpToRow]);
  const rowsHidden = filteredRowIndices.length !== rows.length;
  const move = (index: number, direction: -1 | 1) => {
    if (rowsHidden) return;
    const next = moveRowAt(rows, index, direction);
    if (!next) return;
    onChange(next);
    followPosition(index + direction);
  };

  const selectionGroupFields = Array.isArray(editor.selectionGroupFields)
    ? (editor.selectionGroupFields as unknown[]).map(String)
    : [];
  const groupChoices = selectionGroupFields.flatMap((field) => {
    const values = [
      ...new Set(rows.map((row) => String(row[field] ?? ""))),
    ].filter(Boolean);
    return values.length <= 12 ? values.map((value) => ({ field, value })) : [];
  });
  const bulkColumn = bulkColumns.find((column) => column.key === bulkField);
  const choiceRows = selectedRows.length
    ? selectedRows
    : rows.length
      ? [rows[0]]
      : [];
  const bulkChoiceValues = bulkColumn
    ? choiceRows
        .map((row) => choicesFor(bulkColumn, row))
        .reduce<string[]>(
          (common, values, index) =>
            index === 0
              ? values
              : common.filter((value) => values.includes(value)),
          [],
        )
    : [];
  const bulkSuggestions = Array.isArray(autocomplete[bulkField])
    ? (autocomplete[bulkField] as unknown[]).map(String)
    : [];
  const bulkListId = `bulk-${bulkField}`;

  return (
    <section
      className={`editor-card${editor.layout === "compact" ? " editor-card--compact" : ""}`}
    >
      <div className="editor-heading">
        <span>
          <TableProperties />
        </span>
        <div>
          <strong>{s.t(String(editor.titleKey ?? "rfi.editor.title"))}</strong>
          <small>
            {s.t(String(editor.rowCountKey ?? "rfi.editor.rowCount"), {
              count: rows.length,
            })}
          </small>
        </div>
        <div className="editor-heading-actions">
          {unresolved.size > 0 && (
            <Button variant="ghost" onClick={jumpNextIssue}>{s.t("issues.nextUnresolved")}</Button>
          )}
          {editor.detailsEnabled === true && (
            <Button
              variant="ghost"
              icon={detailsVisible ? <EyeOff /> : <Eye />}
              onClick={() => setDetailsVisible((visible) => !visible)}
            >
              {s.t(
                detailsVisible
                  ? "editor.action.hideDetails"
                  : "editor.action.showDetails",
              )}
            </Button>
          )}
        </div>
      </div>
      <PlanFilterBar
        searchRef={searchRef}
        searchTerm={searchTerm}
        filterMode={filterMode}
        onSearchTermChange={(term) => { setPage(0); setSearchTerm(term); }}
        onFilterModeChange={(mode) => { setPage(0); setFilterMode(mode); }}
        pagination={pages > 1 ? { page, pages, setPage, selectable: editor.selectionEnabled === true } : undefined}
        filteredCount={filteredRowIndices.length}
        totalCount={rows.length}
        s={s}
      />
      {editor.bulkEnabled === true && (
        <fieldset
          className="bulk-editor"
          aria-label={s.t("editor.bulk.title")}
        >
          <PlanSelectionBar
            selectedCount={selectedIds.size}
            onSelectAll={selectAll}
            onSelectNone={selectNone}
            groupChoices={groupChoices}
            compact={editor.layout === "compact"}
            groupField={groupField}
            onSelectGroup={selectGroup}
            s={s}
          />
          <PlanBulkFields
            bulkField={bulkField}
            bulkValue={bulkValue}
            bulkColumns={bulkColumns}
            bulkColumn={bulkColumn}
            bulkChoiceValues={bulkChoiceValues}
            bulkSuggestions={bulkSuggestions}
            bulkListId={bulkListId}
            choiceLabel={choiceLabel}
            canApply={
              Boolean(selectedIds.size) && Boolean(bulkField) && bulkValue !== ""
            }
            onFieldChange={(field) => {
              setBulkField(field);
              setBulkValue("");
            }}
            onValueChange={setBulkValue}
            onApply={applyBulk}
            s={s}
          />
        </fieldset>
      )}
      <small className="review-shortcuts" id={shortcutsId}>{s.t("review.table.shortcuts")}</small>
      <AdjustableDataRegion
        s={s}
        className="editor-scroll"
        label={s.t(String(editor.titleKey ?? "rfi.editor.title"))}
      >
        <table
          ref={tableRef}
          aria-describedby={shortcutsId}
          aria-keyshortcuts="J K Alt+ArrowDown"
          className="editor-table"
          style={{ tableLayout: "fixed", width: `${tableWidth}px`, minWidth: 0 }}
        >
          <colgroup>
            {editor.selectionEnabled === true && (
              <col className="selection-column" style={{ width: 52 }} />
            )}
            {visibleColumns.map((column) => (
              <col key={column.key} style={{ width: columnWidth(column) }} />
            ))}
            {(editor.reorderable === true || editor.duplicateEnabled === true) && (
              <col className="editor-actions-column" style={{ width: 132 }} />
            )}
          </colgroup>
          <PlanTableHead
            showSelection={editor.selectionEnabled === true}
            showActions={
              editor.reorderable === true || editor.duplicateEnabled === true
            }
            allSelected={
              filteredRowIndices.length > 0 &&
              filteredRowIndices.every((index) =>
                selectedIds.has(rowId(rows[index], index)),
              )
            }
            onSelectAll={selectAll}
            onSelectNone={selectNone}
            visibleColumns={visibleColumns}
            columnWidth={columnWidth}
            headerId={headerId}
            onColumnWidthChange={setColumnWidth}
            s={s}
          />
          <tbody>
            {pageRows.map((rowIndex, position) => {
              const row = rows[rowIndex];
              const sheet = String(row._sheet ?? "");
              const groupCount = groupCounts.get(row[groupField]) ?? 0;
              const id = rowId(row, rowIndex);
              const exceptionCode = onAddFollowUpException && reviewCode(row);
              const canToggleEnabled =
                editor.selectionEnabled !== true &&
                typeof row.enabled === "boolean" &&
                row.selectable !== false;
              return (
                <tr
                  key={id}
                  className={selectedIds.has(id) ? "selected-row" : ""}
                  data-unresolved={unresolved.has(rowIndex) || undefined}
                  tabIndex={
                    editor.selectionEnabled === true
                      ? undefined
                      : canToggleEnabled || position === 0 ? 0 : -1
                  }
                  onBlur={editingIndex === rowIndex ? () => setEditingIndex(null) : undefined}
                  onKeyDown={canToggleEnabled ? (event) => {
                    if (event.key === " " && event.target === event.currentTarget) {
                      event.preventDefault();
                      update(rowIndex, "enabled", !row.enabled);
                    }
                  } : undefined}
                >
                  {editor.selectionEnabled === true && (
                    <td className="selection-column">
                      <input
                        aria-label={s.t("editor.selectRow", {
                          row: rowIndex + 1,
                        })}
                        type="checkbox"
                        checked={selectedIds.has(id)}
                        onChange={() => toggleRow(id)}
                      />
                      {groupCount > 1 && (
                        <button
                          type="button"
                          aria-label={s.t("editor.selectGroup")}
                          title={s.t("editor.selectGroup")}
                          onClick={() =>
                            selectGroup(groupField, row[groupField])
                          }
                        >
                          {groupCount}
                        </button>
                      )}
                    </td>
                  )}
                  {visibleColumns.map((column) => {
                    if (column.sheets && !column.sheets.includes(sheet)) {
                      return (
                        <td key={column.key} className="not-applicable">
                          —
                        </td>
                      );
                    }
                    const text = String(row[column.key] ?? "");
                    const displayText =
                      column.display === "localizedKey"
                        ? s.t(text)
                        : column.key === "status" && text
                          ? s.t(`print.status.${text}`)
                          : column.key === "worksheetVisibility" && text
                            ? s.t(`print.worksheet.visibility.${text}`)
                            : displayEditorValue(column, text);
                    const choices = choicesFor(column, row);
                    const suggestions = Array.isArray(autocomplete[column.key])
                      ? (autocomplete[column.key] as unknown[]).map(String)
                      : [];
                    const listId = `editor-${rowIndex}-${column.key}`;
                    const isScanCode =
                      editor.kind === "rfiScan" && column.key === "code";
                    const duplicateScanCode =
                      isScanCode && (scanCodeCounts.get(row.code) ?? 0) > 1;
                    const scanCodeErrorKey = isScanCode
                      ? !isRfiCodeCandidate(row.code)
                        ? "error.rfi.fastScan.codeInvalid"
                        : duplicateScanCode
                          ? "error.rfi.fastScan.targetExists"
                          : undefined
                      : undefined;
                    const origin = fieldOrigins?.[id]?.[column.key];
                    return (
                      <td
                        key={column.key}
                        className={
                          column.kind === "bool" ? "center" : undefined
                        }
                      >
                        <PlanCell
                          column={column}
                          row={row}
                          rowIndex={rowIndex}
                          text={text}
                          displayText={displayText}
                          originLabel={origin?.value === text ? s.t(origin.labelKey) : undefined}
                          choices={choices}
                          choiceLabel={choiceLabel}
                          suggestions={suggestions}
                          listId={listId}
                          isScanCode={isScanCode}
                          scanCodeErrorKey={scanCodeErrorKey}
                          s={s}
                          onChange={(value) => update(rowIndex, column.key, value)}
                        />
                        {column.key === "rfiNo" && exceptionCode && onAddFollowUpException && (
                          addedFollowUpExceptionCodes?.has(exceptionCode) ? (
                            <small>{s.t("prefs.followUpExceptions.saved")}</small>
                          ) : (
                            <button type="button" className="review-exception-action"
                              disabled={exceptionBusy}
                              aria-label={s.t("prefs.followUpExceptions.rowAddAria", { code: exceptionCode })}
                              onClick={() => onAddFollowUpException(exceptionCode)}>
                              {s.t("prefs.followUpExceptions.rowAdd")}
                            </button>
                          )
                        )}
                      </td>
                    );
                  })}
                  {(editor.reorderable === true ||
                    editor.duplicateEnabled === true) && (
                    <PlanRowActions
                      rowIndex={rowIndex}
                      rowCount={rows.length}
                      groupCount={groupCount}
                      reorderable={editor.reorderable === true}
                      duplicateEnabled={editor.duplicateEnabled === true}
                      onMove={rowsHidden ? undefined : move}
                      onDuplicate={duplicate}
                      onRemove={remove}
                      s={s}
                    />
                  )}
                </tr>
              );
            })}
            {filteredRowIndices.length === 0 && (
              <tr>
                <td
                  colSpan={
                    visibleColumns.length +
                    Number(editor.selectionEnabled === true) +
                    Number(editor.reorderable === true || editor.duplicateEnabled === true)
                  }
                  className="empty-filter-cell"
                >
                  {s.t("plan.empty")}
                </td>
              </tr>
            )}
          </tbody>
        </table>
      </AdjustableDataRegion>
    </section>
  );
}
