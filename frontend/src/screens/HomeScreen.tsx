import {
  BadgeCheck,
  CheckCircle2,
  ChevronRight,
  CircleAlert,
  FileCheck2,
  FileSearch,
  FolderOpen,
  LogOut,
  Monitor,
  Moon,
  Pin,
  PinOff,
  Printer,
  RefreshCw,
  RotateCcw,
  Send,
  Shield,
  Sun,
  TableProperties,
  X,
} from "lucide-react";
import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import {
  Button,
  Header,
  IconButton,
} from "../components/ui";
import { Notice } from "../components/feedback";
import {
  type Strings,
} from "../i18n";
import {
  type Bridge,
} from "../lib/bridge";
import {
  type AppPrefs,
  type AuthState,
  type Bootstrap,
  type RecoveryPayload,
  type ThemePreference,
} from "../types";
import {
  Route,
} from "../helpers";
import { getOperationCategory, type OperationCategory } from "../lib/operationCategory";
import { CodeTexture } from "../components/PixelCanvas";
import { HomeStatus } from "./HomeStatus";
import { PdfInspector } from "./PdfInspector";
import { ReleaseTest } from "./ReleaseTest";
import type { RfiEvidenceState } from "./useRfiEvidence";

function getOperationIcon(id: string) {
  switch (id) {
    case "files.batch_print":
      return <Printer />;
    case "rfi.group_files":
      return <FolderOpen />;
    case "rfi.log_add":
      return <TableProperties />;
    case "rfi.follow_up_sync":
      return <RefreshCw />;
    case "rfi.complete_status_sync":
      return <CheckCircle2 />;
    case "rfi.publish_status":
      return <Send />;
    case "rfi.stage_signed_first_pages":
      return <BadgeCheck />;
    case "rfi.system_sync":
      return <Shield />;
    case "rfi.normalize_pdf_orientation":
      return <RotateCcw />;
    case "rfi.process_scans_fast_covers":
      return <FileCheck2 />;
    default:
      return <FileSearch />;
  }
}


export function RecoveryCounts({ payload, s }: { payload: RecoveryPayload; s: Strings }) {
  const { journals, printQueue } = payload;
  return (
    <div className="recovery-counts">
      {journals.length > 0 && (
        <span>{s.t("review.home.journals", {
          count: journals.length,
          unknown: journals.filter((entry) => entry.disposition === "outcome_unknown").length,
        })}</span>
      )}
      {printQueue && (
        <span>{s.t("review.home.print", {
          count: printQueue.resumable,
          unknown: printQueue.counts.uncertain ?? 0,
        })}</span>
      )}
    </div>
  );
}

export function useRecovery(bridge: Bridge) {
  const request = useRef(0);
  const [payload, setPayload] = useState<RecoveryPayload | null>(null);
  const [unavailable, setUnavailable] = useState(false);
  const refresh = useCallback(() => {
    const id = ++request.current;
    setPayload(null);
    setUnavailable(false);
    bridge.call("recovery/list").then(
      (result) => {
        if (id === request.current) setPayload(result);
      },
      () => {
        if (id === request.current) setUnavailable(true);
      },
    );
  }, [bridge]);
  useEffect(() => {
    refresh();
    return () => {
      request.current += 1;
    };
  }, [refresh]);
  return { payload, unavailable, refresh };
}

function HomeRecovery({ bridge, s, onOpen }: { bridge: Bridge; s: Strings; onOpen: () => void }) {
  const { payload, unavailable, refresh } = useRecovery(bridge);
  if (unavailable) {
    return (
      <div className="home-recovery" role="alert">
        <span>{s.t("review.home.unavailable")}</span>
        <Button variant="secondary" icon={<RefreshCw />} onClick={refresh}>
          {s.t("action.retry")}
        </Button>
      </div>
    );
  }
  if (!payload || (!payload.journals.length && !payload.printQueue)) return null;
  return (
    <section className="home-recovery" aria-label={s.t("recovery.title")}>
      <RecoveryCounts payload={payload} s={s} />
      <Button variant="secondary" icon={<CircleAlert />} onClick={onOpen}>
        {s.t("review.home.open")}
      </Button>
    </section>
  );
}

export function HomeScreen({
  bridge,
  bootstrap,
  evidence,
  s,
  onAuth,
  onPrefs,
  navigate,
  onQuickSearch,
}: {
  bridge: Bridge;
  bootstrap: Bootstrap;
  evidence: RfiEvidenceState;
  s: Strings;
  onAuth: (auth: AuthState) => void;
  onPrefs?: (prefs: AppPrefs) => void;
  navigate: (route: Route) => void;
  onQuickSearch?: () => void;
}) {
  const signOut = async () => onAuth(await bridge.call("auth/signOut"));
  const [searchQuery, setSearchQuery] = useState("");
  const [activeCategory, setActiveCategory] =
    useState<OperationCategory>("all");

  const filteredOperations = useMemo(() => {
    return bootstrap.operations.filter((op) => {
      if (
        activeCategory !== "all" &&
        getOperationCategory(op.id) !== activeCategory
      ) {
        return false;
      }
      if (!searchQuery.trim()) return true;
      const q = searchQuery.trim().toLowerCase();
      const title = s.t(op.titleKey).toLowerCase();
      const desc = s.t(op.descriptionKey).toLowerCase();
      return (
        title.includes(q) || desc.includes(q) || op.id.toLowerCase().includes(q)
      );
    });
  }, [bootstrap.operations, activeCategory, searchQuery, s]);
  const primaryScan = bootstrap.operations.find(
    (operation) => operation.id === "rfi.process_scans_fast_covers",
  );
  const promotePrimaryScan =
    activeCategory === "all" && !searchQuery.trim();
  const [recentIds, setRecentIds] = useState<string[]>([]);
  const ownEmail = bootstrap.auth.session?.email;
  useEffect(() => {
    let active = true;
    bridge
      .call("history/list", { limit: 30 })
      .then((history) => {
        if (!active) return;
        const ids: string[] = [];
        for (const row of history.rows) {
          const own = !row.fromCloud || row.userEmail === ownEmail;
          if (own && !ids.includes(row.opId)) ids.push(row.opId);
        }
        setRecentIds(ids);
      })
      .catch(() => {
        // Recent shortcuts are optional; History reports real failures.
      });
    return () => {
      active = false;
    };
  }, [bridge, ownEmail]);
  const recentOperations = recentIds
    .map((id) => bootstrap.operations.find((operation) => operation.id === id))
    .filter((operation) => operation !== undefined)
    // The primary scan already has its own card right above.
    .filter((operation) => operation.id !== primaryScan?.id)
    .slice(0, 3);
  const pinnedIds = bootstrap.prefs.pinnedOperations ?? [];
  const pinRank = (id: string) => {
    const index = pinnedIds.indexOf(id);
    return index === -1 ? pinnedIds.length : index;
  };
  // The sort is stable, so unpinned operations keep their registry order.
  const listedOperations = filteredOperations
    .filter((operation) => !promotePrimaryScan || operation.id !== primaryScan?.id)
    .sort((left, right) => pinRank(left.id) - pinRank(right.id));
  const [pinError, setPinError] = useState("");
  const togglePin = async (id: string) => {
    setPinError("");
    try {
      const updated = await bridge.call("settings/update", {
        pinnedOperations: pinnedIds.includes(id)
          ? pinnedIds.filter((item) => item !== id)
          : [...pinnedIds, id],
      });
      onPrefs?.(updated);
    } catch {
      setPinError(s.t("home.pinFailed"));
    }
  };

  const latestTheme = useRef(bootstrap.prefs.theme);
  latestTheme.current = bootstrap.prefs.theme;

  const toggleTheme = useCallback(async () => {
    if (!onPrefs) return;
    const current = latestTheme.current;
    const nextTheme: ThemePreference =
      current === "system" ? "light" : current === "light" ? "dark" : "system";
    try {
      const updated = await bridge.call("settings/update", {
        theme: nextTheme,
      });
      onPrefs(updated);
    } catch {
      // Ignore background failure
    }
  }, [bridge, onPrefs]);

  useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.altKey && (event.key === "t" || event.key === "T")) {
        event.preventDefault();
        void toggleTheme();
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [toggleTheme]);

  return (
    <div className="screen">
      <Header
        title={s.t("home.title")}
        titleAs="h1"
        trailing={
          <>
            <div className="safe-badge" title={s.t("ops.subheading")}>
            <Shield /> {s.t("home.previewFirst")}{" "}
            <span aria-hidden="true">·</span>
            <span>v{bootstrap.version}</span>
          </div>
            <IconButton
              label={s.t("action.toggleTheme")}
              onClick={() => void toggleTheme()}
            >
              {bootstrap.prefs.theme === "dark" ? (
                <Moon />
              ) : bootstrap.prefs.theme === "light" ? (
                <Sun />
              ) : (
                <Monitor />
              )}
            </IconButton>
            <IconButton
              label={s.t("auth.signOut")}
              onClick={() => void signOut()}
            >
              <LogOut />
            </IconButton>
          </>
        }
      />
      <main className="dashboard-pane">
        <HomeRecovery
          key={ownEmail}
          bridge={bridge}
          s={s}
          onOpen={() => navigate({ name: "recovery" })}
        />
        {bootstrap.auth.isAdmin && <ReleaseTest bridge={bridge} s={s} quiet />}
        <HomeStatus
          evidence={evidence}
          s={s}
          onOpen={() => navigate({ name: "rfiDashboard" })}
        />
        <div className={`home-body ${primaryScan && promotePrimaryScan ? "with-scan" : ""}`}>
        {primaryScan && promotePrimaryScan && (
          <button
            type="button"
            className="primary-scan-card"
            onClick={() =>
              navigate({ name: "operation", operation: primaryScan })
            }
          >
            <CodeTexture />
            <span className="primary-scan-copy">
              <strong>{s.t(primaryScan.titleKey)}</strong>
              <small title={s.t(primaryScan.descriptionKey)}>{s.t(primaryScan.descriptionKey)}</small>
            </span>
            <ChevronRight aria-hidden="true" />
          </button>
        )}
        <div className="home-operations">
        {recentOperations.length > 0 && (
          <nav className="recent-operations" aria-label={s.t("home.recent")}>
            <span className="recent-operations-label">{s.t("home.recent")}</span>
            {recentOperations.map((operation) => (
              <button
                type="button"
                className="category-chip"
                key={operation.id}
                onClick={() => navigate({ name: "operation", operation })}
              >
                {getOperationIcon(operation.id)}
                {s.t(operation.titleKey)}
              </button>
            ))}
          </nav>
        )}
        <div className="dashboard-grid workspace-dashboard-grid">
          <section className="dashboard-section">
            <h2 className="visually-hidden">{s.t("ops.heading")}</h2>
            <div className="operation-toolbar">
            <div className="operation-search-bar">
              <FileSearch className="search-icon" />
              <input
                type="text"
                className="operation-search-input"
                aria-label={s.t("ops.search.placeholder")}
                placeholder={s.t("ops.search.placeholder")}
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
              />
              {searchQuery && (
                <button
                  type="button"
                  className="search-clear-btn"
                  onClick={() => setSearchQuery("")}
                  aria-label={s.t("action.cancel")}
                >
                  <X />
                </button>
              )}
              {!searchQuery && onQuickSearch && (
                <button
                  type="button"
                  className="quick-search-hint"
                  title={s.t("palette.title")}
                  aria-label={s.t("palette.title")}
                  aria-keyshortcuts="Control+K Meta+K"
                  onClick={onQuickSearch}
                >
                  {/Mac/.test(navigator.userAgent) ? "⌘K" : "Ctrl K"}
                </button>
              )}
            </div>
            <div className="category-filter-chips">
              {(["all", "scans", "excel", "mail", "system"] as const).filter((cat) =>
                cat === "all" || bootstrap.operations.some((op) => getOperationCategory(op.id) === cat),
              ).map(
                (cat) => (
                  <button
                    key={cat}
                    type="button"
                    className={`category-chip ${activeCategory === cat ? "active" : ""}`}
                    aria-pressed={activeCategory === cat}
                    onClick={() => setActiveCategory(cat)}
                  >
                    {s.t(`ops.category.${cat}`)}
                  </button>
                ),
              )}
            </div>
            </div>
            {pinError && <Notice kind="error">{pinError}</Notice>}
            {filteredOperations.length === 0 ? (
              <div className="empty-search-state">
                <CircleAlert />
                <p>
                  {s.t("ops.emptySearch", {
                    query: searchQuery,
                  })}
                </p>
                <Button
                  variant="secondary"
                  onClick={() => {
                    setSearchQuery("");
                    setActiveCategory("all");
                  }}
                >
                  {s.t("action.cancel")}
                </Button>
              </div>
            ) : (
              <div className="operation-list">
                {listedOperations.map((operation) => {
                  const pinned = pinnedIds.includes(operation.id);
                  const titleId = `operation-title-${operation.id}`;
                  return (
                    <div className="operation-row" key={operation.id}>
                      <button
                        type="button"
                        className="operation-card"
                        onClick={() => navigate({ name: "operation", operation })}
                      >
                        <span className="operation-icon">
                          {getOperationIcon(operation.id)}
                        </span>
                        <span className="operation-copy">
                          <strong id={titleId}>{s.t(operation.titleKey)}</strong>
                          <small title={s.t(operation.descriptionKey)}>
                            {s.t(operation.descriptionKey)}
                          </small>
                        </span>
                      </button>
                      <button
                        type="button"
                        className="icon-button operation-pin"
                        title={s.t(pinned ? "home.unpin" : "home.pin")}
                        aria-label={s.t(pinned ? "home.unpin" : "home.pin")}
                        aria-describedby={titleId}
                        onClick={() => void togglePin(operation.id)}
                      >
                        {pinned ? <PinOff /> : <Pin />}
                      </button>
                    </div>
                  );
                })}
              </div>
            )}
          </section>
        </div>
        </div>
        </div>
        <PdfInspector bridge={bridge} s={s} />
      </main>
    </div>
  );
}
