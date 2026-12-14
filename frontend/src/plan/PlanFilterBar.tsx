import type { Ref } from "react";
import { type Strings } from "../i18n";
import { type PlanRowFilter } from "./editorRules";

/** Search box and filter tabs above the plan table, with the filtered row count. */
export function PlanFilterBar({
  searchRef,
  searchTerm,
  filterMode,
  onSearchTermChange,
  onFilterModeChange,
  filteredCount,
  totalCount,
  pagination,
  s,
}: {
  searchRef?: Ref<HTMLInputElement>;
  searchTerm: string;
  filterMode: PlanRowFilter;
  onSearchTermChange: (value: string) => void;
  onFilterModeChange: (mode: PlanRowFilter) => void;
  filteredCount: number;
  totalCount: number;
  pagination?: { page: number; pages: number; setPage: (page: number) => void; selectable: boolean };
  s: Strings;
}) {
  return (
    <div className="table-filter-bar">
      <div className="table-search-box">
        <input
          ref={searchRef}
          aria-keyshortcuts="Control+F Meta+F"
          type="search"
          aria-label={s.t("filter.searchPlaceholder")}
          placeholder={s.t("filter.searchPlaceholder")}
          value={searchTerm}
          onChange={(event) => onSearchTermChange(event.target.value)}
        />
      </div>
      <div className="table-filter-tabs">
        <button
          type="button"
          className={`filter-tab ${filterMode === "all" ? "filter-tab--active" : ""}`}
          aria-pressed={filterMode === "all"}
          onClick={() => {
            onSearchTermChange("");
            onFilterModeChange("all");
          }}
        >
          {s.t("filter.all")}
        </button>
        <button
          type="button"
          className={`filter-tab ${filterMode === "changes" ? "filter-tab--active" : ""}`}
          aria-pressed={filterMode === "changes"}
          onClick={() => onFilterModeChange("changes")}
        >
          {s.t("filter.changes")}
        </button>
        <button
          type="button"
          className={`filter-tab ${filterMode === "review" ? "filter-tab--active" : ""}`}
          aria-pressed={filterMode === "review"}
          onClick={() => onFilterModeChange("review")}
        >
          {s.t("filter.manualReview")}
        </button>
      </div>
      {pagination && (
        <nav className="review-pages" aria-label={s.t("review.page.label")}>
          <button type="button" disabled={pagination.page === 0}
            onClick={() => pagination.setPage(pagination.page - 1)}>
            {s.t("review.page.previous")}
          </button>
          <output>{s.t("review.page.position", { page: pagination.page + 1, pages: pagination.pages })}</output>
          <button type="button" disabled={pagination.page + 1 === pagination.pages}
            onClick={() => pagination.setPage(pagination.page + 1)}>
            {s.t("review.page.next")}
          </button>
        </nav>
      )}
      {(pagination || searchTerm !== "" || filterMode !== "all") && (
        <div role="status" className="table-filter-count">
          <span>
            {s.t(pagination ? "review.page.matches" : "table.filterCount", {
              filtered: filteredCount,
              total: totalCount,
            })}
          </span>
          {pagination?.selectable && <span>{s.t("review.page.selection")}</span>}
          <span>{s.t("review.table.scope")}</span>
        </div>
      )}
    </div>
  );
}
