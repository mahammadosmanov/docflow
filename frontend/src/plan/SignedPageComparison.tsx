import "./SignedPageComparison.css";
import { ArrowLeft, ArrowRight } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Notice } from "../components/feedback";
import { Button } from "../components/ui";
import { Modal } from "../components/Modal";
import { type Strings } from "../i18n";
import { type Plan } from "../types";

export function safePngThumbnail(value: unknown): string | null {
  const prefix = "data:image/png;base64,";
  const pngSignature = "iVBORw0KGgo";
  const payload = typeof value === "string" ? value.slice(prefix.length) : "";
  if (
    typeof value !== "string" ||
    !value.startsWith(prefix) ||
    value.length > 1_100_000 ||
    !payload.startsWith(pngSignature) ||
    payload.length % 4 !== 0 ||
    !/^[A-Za-z0-9+/]*={0,2}$/.test(payload)
  ) {
    return null;
  }
  return value;
}

type ComparisonImages = { archive: string | null; signed: string | null };

export type SignedComparisonLoader = (
  planId: string,
  rowId: string,
  archiveChoice: string,
) => Promise<ComparisonImages>;

export function SignedPageComparison({
  plan,
  editorRows,
  focusCode,
  s,
  loadComparison,
}: {
  plan: Plan;
  editorRows: Record<string, unknown>[];
  focusCode: string;
  s: Strings;
  loadComparison?: SignedComparisonLoader;
}) {
  const [zoom, setZoom] = useState(100);
  const scroll = useRef({ top: 0, left: 0 });
  const sectionRef = useRef<HTMLElement>(null);
  const raw =
    plan.meta?.pageComparisons && typeof plan.meta.pageComparisons === "object"
      ? (plan.meta.pageComparisons as Record<string, unknown>)
      : {};
  const onDemand = plan.meta?.pageComparisonOnDemand === true && loadComparison;
  const available = editorRows.filter(
    (row) => typeof row._rowId === "string" && row._rowId,
  );
  const availableIds = available.map((row) => String(row._rowId));
  const [selectedId, setSelectedId] = useState(availableIds[0] ?? "");
  const [expanded, setExpanded] = useState<"archive" | "signed" | null>(null);
  const [failed, setFailed] = useState<{
    key: string;
    side: keyof ComparisonImages;
    image: string;
  }[]>([]);
  const [request, setRequest] = useState<{
    key: string;
    images?: ComparisonImages | null;
  } | null>(null);
  const availableSignature = availableIds.join("\u0000");
  // availableSignature encodes availableIds; the effect only needs to re-run when the id list changes.
  // biome-ignore lint/correctness/useExhaustiveDependencies: availableIds is keyed by availableSignature
  useEffect(() => {
    if (!availableIds.includes(selectedId)) {
      setSelectedId(availableIds[0] ?? "");
    }
  }, [availableSignature, selectedId]);
  // biome-ignore lint/correctness/useExhaustiveDependencies: available is keyed by availableSignature
  useEffect(() => {
    if (!focusCode) return;
    const row = available.find((candidate) => candidate.code === focusCode);
    if (!row) return;
    setSelectedId(String(row._rowId));
    sectionRef.current?.scrollIntoView?.({ block: "nearest" });
  }, [availableSignature, focusCode]);
  const omitted =
    typeof plan.meta?.pagePreviewOmitted === "number"
      ? plan.meta.pagePreviewOmitted
      : 0;
  if (available.length === 0) {
    if (request) setRequest(null);
    if (failed.length) setFailed([]);
    return omitted > 0 ? (
      <Notice kind="warning">{s.t("rfi.signed.previewUnavailable")}</Notice>
    ) : null;
  }
  const selected =
    available.find((row) => row._rowId === selectedId) ?? available[0];
  const rowId = String(selected._rowId);
  const comparison = (raw[rowId] ?? {}) as Record<string, unknown>;
  const archives =
    comparison.archives && typeof comparison.archives === "object"
      ? (comparison.archives as Record<string, unknown>)
      : {};
  const archiveToken =
    typeof selected.archiveFile === "string" ? selected.archiveFile : "";
  const comparisonKey = JSON.stringify([plan.planId, rowId, archiveToken]);
  // Drop the request even if the operator returns to the same choice later.
  if (request && request.key !== comparisonKey) setRequest(null);
  const current = request?.key === comparisonKey ? request : null;
  const loading = current !== null && current.images === undefined;
  const embedded = {
    archive: archiveToken ? archives[archiveToken] : null,
    signed: comparison.signed,
  };
  // Keep both rejected sources per side, including during an explicit reload.
  const relevant = failed.filter(({ key, side, image }) =>
    key === comparisonKey &&
    (image === embedded[side] || loading || image === current?.images?.[side]),
  );
  if (relevant.length !== failed.length) setFailed(relevant);
  const thumbnail = (side: keyof ComparisonImages) => {
    for (const candidate of [embedded[side], current?.images?.[side]]) {
      const image = safePngThumbnail(candidate);
      if (image && !relevant.some((item) => item.side === side && item.image === image)) {
        return image;
      }
    }
    return null;
  };
  const markFailed = (side: keyof ComparisonImages, image: string | null) => {
    if (!image) return;
    setFailed((previous) => [...previous, { key: comparisonKey, side, image }]);
  };
  const archivePreview = archiveToken ? thumbnail("archive") : null;
  const signedPreview = thumbnail("signed");
  const needsLoad =
    !signedPreview || (Boolean(archiveToken) && !archivePreview);
  const requestComparison = async () => {
    if (!onDemand || loading) return;
    const pending = { key: comparisonKey };
    setRequest(pending);
    let images: ComparisonImages | null;
    try {
      images = await onDemand(plan.planId, rowId, archiveToken);
    } catch {
      images = null;
    }
    setRequest((active) =>
      active === pending ? { ...pending, images } : active,
    );
  };
  const code = typeof selected.code === "string" ? selected.code : rowId;
  const signedFile =
    typeof selected.signedFile === "string" ? selected.signedFile : "";
  const choiceLabels =
    plan.meta?.editor && typeof plan.meta.editor === "object"
      ? ((plan.meta.editor as Record<string, unknown>).choiceLabels as
          | Record<string, unknown>
          | undefined)
      : undefined;
  const archiveLabels =
    choiceLabels?.archiveFile && typeof choiceLabels.archiveFile === "object"
      ? (choiceLabels.archiveFile as Record<string, unknown>)
      : {};
  const archiveFile =
    typeof archiveLabels[archiveToken] === "string"
      ? String(archiveLabels[archiveToken])
      : "";
  const selectedIndex = available.findIndex(
    (row) => String(row._rowId) === String(selected._rowId),
  );
  const selectOffset = (offset: number) => {
    const target = available[selectedIndex + offset];
    if (target) setSelectedId(String(target._rowId));
  };
  const unresolved = (row: Record<string, unknown>) =>
    row.enabled !== false && !row.archiveFile;
  const next =
    available.find((row, index) => index > selectedIndex && unresolved(row)) ??
    available.find(unresolved);
  const nextUnresolved = next && (
    <Button
      variant="secondary"
      disabled={next === selected}
      onClick={() => setSelectedId(String(next._rowId))}
    >
      {s.t("review.compare.nextUnresolved")}
    </Button>
  );
  const navigation = (
    <div className="signed-page-comparison-selector">
      <button
        type="button"
        aria-label={s.t("rfi.signed.previewPrevious")}
        disabled={selectedIndex <= 0}
        onClick={() => selectOffset(-1)}
      >
        <ArrowLeft aria-hidden="true" />
      </button>
      {available.length > 1 ? (
        <select
          aria-label={s.t("rfi.signed.previewRfi")}
          value={String(selected._rowId)}
          onChange={(event) => setSelectedId(event.target.value)}
        >
          {available.map((row) => (
            <option key={String(row._rowId)} value={String(row._rowId)}>
              {typeof row.code === "string" ? row.code : String(row._rowId)}
            </option>
          ))}
        </select>
      ) : (
        <span className="signed-page-comparison-code">{code}</span>
      )}
      <button
        type="button"
        aria-label={s.t("rfi.signed.previewNext")}
        disabled={selectedIndex >= available.length - 1}
        onClick={() => selectOffset(1)}
      >
        <ArrowRight aria-hidden="true" />
      </button>
    </div>
  );
  const load = onDemand && needsLoad && (
    <div className="scan-comparison-load">
      <Button
        variant="secondary"
        disabled={loading}
        onClick={() => void requestComparison()}
      >
        {s.t("rfi.signed.previewLoad")}
      </Button>
      {loading && <span role="status">{s.t("rfi.signed.previewLoading")}</span>}
    </div>
  );
  const pages = {
    archive: {
      image: archivePreview,
      label: s.t("rfi.signed.previewArchive"),
      alt: s.t("rfi.signed.previewArchiveAlt", { code }),
      filename: archiveFile,
      badge: s.t("rfi.signed.previewBefore"),
    },
    signed: {
      image: signedPreview,
      label: s.t("rfi.signed.previewSigned"),
      alt: s.t("rfi.signed.previewSignedAlt", { code }),
      filename: signedFile,
      badge: s.t("rfi.signed.previewAfter"),
    },
  };
  const sides = ["archive", "signed"] as const;
  const empty = (side: (typeof sides)[number]) => (
    <div className="signed-page-preview-empty">
      {side === "archive" && !archiveToken
        ? s.t("rfi.signed.previewChooseArchive")
        : loading
          ? s.t("rfi.signed.previewLoading")
          : onDemand && !current
            ? s.t("rfi.signed.previewLoadHint")
            : s.t("rfi.signed.previewUnavailable")}
    </div>
  );
  const page = expanded && pages[expanded];
  return (
    <>
      <section
        id="signed-page-comparison"
        ref={sectionRef}
        className="signed-page-comparison"
        aria-labelledby="signed-page-comparison-title"
      >
        <div className="signed-page-comparison-heading">
          <div>
            <strong id="signed-page-comparison-title">
              {s.t("rfi.signed.previewTitle")}
            </strong>
            <span>{s.t("rfi.signed.previewHelp")}</span>
          </div>
          {nextUnresolved}
          {navigation}
        </div>
        <div className="signed-page-change-summary">
          <span>{s.t("rfi.signed.previewArchive")}</span>
          <ArrowRight aria-hidden="true" />
          <strong>{s.t("rfi.signed.previewSigned")}</strong>
          <small>{s.t("rfi.signed.previewOnlyPageOne")}</small>
        </div>
        {load}
        <div className="signed-page-comparison-grid">
          {sides.map((side) => {
            const { badge, label, filename, image, alt } = pages[side];
            return (
              <figure key={side}>
                <figcaption>
                  <span>{badge}</span>
                  <strong>{label}</strong>
                  {filename && <small title={filename}>{filename}</small>}
                </figcaption>
                {image ? (
                  <button
                    type="button"
                    className="signed-page-preview-button"
                    aria-label={`${alt} · ${s.t("rfi.signed.previewEnlarge")}`}
                    onClick={() => setExpanded(side)}
                  >
                    <img
                      key={comparisonKey}
                      src={image}
                      alt={alt}
                      onError={() => markFailed(side, image)}
                    />
                    <span>{s.t("rfi.signed.previewEnlarge")}</span>
                  </button>
                ) : (
                  empty(side)
                )}
              </figure>
            );
          })}
        </div>
        {!onDemand && omitted > 0 && (
          <small>{s.t("rfi.signed.previewOmitted", { count: omitted })}</small>
        )}
      </section>
      {expanded && page && (
        <Modal
          title={`${code} · ${page.label}`}
          closeLabel={s.t("action.close")}
          onClose={() => {
            // Modal restores its opener if still mounted. The new row may have no preview.
            sectionRef.current
              ?.querySelector<HTMLElement>("select")
              ?.focus({ preventScroll: true });
            setExpanded(null);
          }}
        >
          <div className="scan-comparison-tools">
            {navigation}
            {nextUnresolved}
            {sides.map((side) => (
              <button
                key={side}
                className="button secondary"
                type="button"
                aria-pressed={expanded === side}
                onClick={() => setExpanded(side)}
              >
                {pages[side].label}
              </button>
            ))}
          </div>
          <small aria-live="polite">
            {page.alt} · {page.filename || page.label}
          </small>
          {load}
          <section
            className="scan-comparison-viewport"
            aria-label={page.alt}
            // biome-ignore lint/a11y/noNoninteractiveTabindex: keyboard users need focus to pan and switch rows.
            tabIndex={0}
            aria-keyshortcuts="Alt+ArrowLeft Alt+ArrowRight"
            onKeyDown={(event) => {
              if (
                !event.altKey ||
                !["ArrowLeft", "ArrowRight"].includes(event.key)
              )
                return;
              event.preventDefault();
              selectOffset(event.key === "ArrowLeft" ? -1 : 1);
            }}
            onScroll={({ currentTarget }) => {
              if (currentTarget.querySelector("img[data-ready]"))
                scroll.current = {
                  top: currentTarget.scrollTop,
                  left: currentTarget.scrollLeft,
                };
            }}
          >
            {page.image ? (
              <img
                key={`${comparisonKey}:${expanded}`}
                src={page.image}
                alt={page.alt}
                onError={() => markFailed(expanded, page.image)}
                style={{ width: `${zoom}%` }}
                onLoad={({ currentTarget }) => {
                  const viewport = currentTarget.parentElement;
                  if (!viewport) return;
                  viewport.scrollTop = scroll.current.top;
                  viewport.scrollLeft = scroll.current.left;
                  currentTarget.dataset.ready = "true";
                }}
              />
            ) : (
              empty(expanded)
            )}
          </section>
          <div className="scan-comparison-tools">
            <button
              className="button secondary"
              type="button"
              aria-label={s.t("review.compare.zoomOut")}
              disabled={zoom <= 100}
              onClick={() => setZoom(zoom - 25)}
            >
              −
            </button>
            <output>{zoom}%</output>
            <button
              className="button secondary"
              type="button"
              aria-label={s.t("review.compare.zoomIn")}
              disabled={zoom >= 300}
              onClick={() => setZoom(zoom + 25)}
            >
              +
            </button>
          </div>
        </Modal>
      )}
    </>
  );
}
