import {
  RefreshCw,
  XCircle,
} from "lucide-react";
import {
  Activity,
  lazy,
  Suspense,
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import {
  Button,
} from "./components/ui";
import {
  Centered,
  EmptyState,
} from "./components/feedback";
import {
  loadLocale,
  makeStrings,
  systemLocale,
} from "./i18n";
import {
  getBridge,
} from "./lib/bridge";
import {
  type AppPrefs,
  type AuthState,
  type Bootstrap,
} from "./types";
import {
  Route,
  applyAppearance,
} from "./helpers";
import { AppFrame, Splash } from "./AppFrame";
import { QuickSearch } from "./QuickSearch";
import {
  LoginScreen,
  PendingScreen,
} from "./screens/AuthScreens";
import {
  HomeScreen,
} from "./screens/HomeScreen";
import {
  OperationScreen,
} from "./screens/OperationScreen";
import {
  SettingsScreen,
} from "./screens/SettingsScreen";
import { useRfiEvidence } from "./screens/useRfiEvidence";

// Rarely opened routes load on first visit to keep the initial bundle smaller.
const ReviewScreen = lazy(() =>
  import("./screens/ReviewScreen").then((module) => ({ default: module.ReviewScreen })),
);
const RfiDashboard = lazy(() =>
  import("./screens/RfiDashboard").then((module) => ({ default: module.RfiDashboard })),
);
const TemplatesScreen = lazy(() =>
  import("./screens/TemplatesScreen").then((module) => ({
    default: module.TemplatesScreen,
  })),
);
const HistoryScreen = lazy(() =>
  import("./screens/HistoryScreen").then((module) => ({ default: module.HistoryScreen })),
);
const RecoveryScreen = lazy(() =>
  import("./screens/RecoveryScreen").then((module) => ({ default: module.RecoveryScreen })),
);
const AdminScreen = lazy(() =>
  import("./screens/AdminScreen").then((module) => ({ default: module.AdminScreen })),
);

export function App() {
  const bridge = useMemo(() => getBridge(), []);
  const initialStrings = useMemo(() => makeStrings(null), []);
  const [bootstrap, setBootstrap] = useState<Bootstrap | null>(null);
  const evidence = useRfiEvidence(bridge, bootstrap?.auth.user?.id);
  const [fatal, setFatal] = useState("");
  const [searchOpen, setSearchOpen] = useState(false);
  const [route, setRoute] = useState<Route>({ name: "home" });
  const [operationTabs, setOperationTabs] = useState<Array<{ id: string; route: Extract<Route, { name: "operation" }> }>>([]);
  const [activeOperationTab, setActiveOperationTab] = useState<string | null>(null);
  const activeOperationTabRef = useRef<string | null>(null);
  const tabSequence = useRef(0);
  const applyLocked = useRef(false);
  const operationStatus = useRef(new Map<string, { pending: boolean; busy: boolean }>());
  const tabListRef = useRef<HTMLDivElement>(null);
  const confirm = (message: string) => window.confirm(message);
  const leaveGuard = useRef<((go: () => void) => void) | null>(null);
  const workspaceBusy = () => [...operationStatus.current.values()].some((status) => status.busy);
  useLayoutEffect(() => {
    activeOperationTabRef.current = route.name === "operation" ? activeOperationTab : null;
  }, [route.name, activeOperationTab]);

  const load = useCallback(async () => {
    setFatal("");
    try {
      const value = await bridge.call("app/bootstrap");
      await loadLocale(value.prefs.locale ?? systemLocale());
      setBootstrap(value);
      applyAppearance(value.prefs);
    } catch (error) {
      setFatal(error instanceof Error ? error.message : String(error));
    }
  }, [bridge]);

  useEffect(() => {
    void load();
  }, [load]);

  if (!bootstrap) {
    return fatal ? (
      <Centered>
        <EmptyState
          icon={<XCircle />}
          title={initialStrings.t("bootstrap.fatalTitle")}
          message={fatal}
          action={
            <Button onClick={() => void load()} icon={<RefreshCw />}>
              {initialStrings.t("bootstrap.retry")}
            </Button>
          }
        />
      </Centered>
    ) : (
      <Splash />
    );
  }

  const s = makeStrings(bootstrap.prefs.locale);
  const updateAuth = (auth: AuthState) => {
    if (bootstrap?.auth.user?.id !== auth.user?.id || !auth.signedIn || !auth.allowed) {
      setOperationTabs([]);
      setActiveOperationTab(null);
      operationStatus.current.clear();
    }
    setBootstrap((current) => current ? { ...current, auth } : current);
  };
  const openRoute = (next: Route) => {
    if (workspaceBusy()) return;
    if (next.name !== "operation") {
      setRoute(next);
      return;
    }
    const existing = operationTabs.find((tab) =>
      tab.route.operation.id === next.operation.id &&
      JSON.stringify(tab.route.initialValues ?? null) === JSON.stringify(next.initialValues ?? null) &&
      tab.route.initialPlan?.planId === next.initialPlan?.planId,
    );
    const tab = existing ?? { id: `operation-${++tabSequence.current}`, route: next };
    if (!existing) setOperationTabs((tabs) => [...tabs, tab]);
    setActiveOperationTab(tab.id);
    setRoute(next);
  };
  const activateOperationTab = (id: string) => {
    if (id === activeOperationTab && route.name === "operation") return;
    if (applyLocked.current || workspaceBusy()) return;
    const next = operationTabs.find((tab) => tab.id === id);
    if (!next) return;
    setActiveOperationTab(id);
    setRoute(next.route);
  };
  const closeOperationTab = (id: string) => {
    if (applyLocked.current || workspaceBusy() || operationStatus.current.get(id)?.busy) return;
    if (operationStatus.current.get(id)?.pending && !confirm(s.t("workspace.closeConfirm"))) return;
    const remaining = operationTabs.filter((tab) => tab.id !== id);
    setOperationTabs(remaining);
    operationStatus.current.delete(id);
    if (activeOperationTab === id) {
      const next = remaining.at(-1);
      setActiveOperationTab(next?.id ?? null);
      if (route.name === "operation") setRoute(next?.route ?? { name: "home" });
    }
  };
  const updatePrefs = (prefs: AppPrefs) => {
    applyAppearance(prefs);
    void loadLocale(prefs.locale ?? systemLocale()).then(() =>
      setBootstrap((current) => (current ? { ...current, prefs } : current)),
    );
  };

  if (route.name === "settings" && (!bootstrap.auth.signedIn || !bootstrap.auth.allowed)) {
    return <SettingsScreen bridge={bridge} auth={bootstrap.auth} prefs={bootstrap.prefs} s={s}
      onPrefs={updatePrefs} onAuth={updateAuth} onBack={() => setRoute({ name: "home" })} />;
  }
  if (!bootstrap.auth.signedIn) {
    return (
      <LoginScreen
        bridge={bridge}
        s={s}
        onAuth={updateAuth}
        onSettings={() => setRoute({ name: "settings", back: "login" })}
      />
    );
  }

  if (!bootstrap.auth.allowed) {
    return (
      <PendingScreen
        bridge={bridge}
        auth={bootstrap.auth}
        s={s}
        onAuth={updateAuth}
        onSettings={() => setRoute({ name: "settings", back: "pending" })}
      />
    );
  }

  const navigate = (next: Route) => {
    if (applyLocked.current || workspaceBusy()) return;
    if (leaveGuard.current) leaveGuard.current(() => openRoute(next));
    else openRoute(next);
  };
  const generateFromTemplate = (code: string, codes: string[]) => {
    const operation = bootstrap.operations.find(
      (item) => item.id === "templates.generate_document",
    );
    if (!operation) return;
    navigate({
      name: "operation",
      operation: {
        ...operation,
        schema: operation.schema.map((param) =>
          param.name === "template" ? { ...param, choices: codes } : param,
        ),
      },
      initialValues: { template: code },
    });
  };

  const page = (() => {
    switch (route.name) {
      case "operation":
        return null;
      case "settings":
        return (
          <SettingsScreen
            bridge={bridge}
            auth={bootstrap.auth}
            prefs={bootstrap.prefs}
            s={s}
            onPrefs={updatePrefs}
            onAuth={updateAuth}
            onBack={() => setRoute({ name: "home" })}
            section={route.section}
          />
        );
      case "review":
        return (
          <ReviewScreen
            bridge={bridge}
            destination={route.destination}
            s={s}
            onBack={() => setRoute({ name: "home" })}
          />
        );
      case "rfiDashboard":
        return <RfiDashboard evidence={evidence} s={s} onBack={() => setRoute({ name: "home" })} />;
      case "templates":
        return (
          <TemplatesScreen
            leaveGuard={leaveGuard}
            bridge={bridge}
            s={s}
            onBack={() => setRoute({ name: "home" })}
            onGenerate={generateFromTemplate}
          />
        );
      case "history":
        return (
          <HistoryScreen
            bridge={bridge}
            s={s}
            operations={bootstrap.operations}
            onBack={() => setRoute({ name: "home" })}
          />
        );
      case "recovery":
        return (
          <RecoveryScreen
            bridge={bridge}
            operations={bootstrap.operations}
            s={s}
            onBack={() => setRoute({ name: "home" })}
            onOpenOperation={(operation) =>
              openRoute({ name: "operation", operation })
            }
          />
        );
      case "admin":
        return (
          <AdminScreen
            bridge={bridge}
            auth={bootstrap.auth}
            s={s}
            onBack={() => setRoute({ name: "home" })}
          />
        );
      default:
        return (
          <HomeScreen
            bridge={bridge}
            bootstrap={bootstrap}
            evidence={evidence}
            s={s}
            onAuth={updateAuth}
            onPrefs={updatePrefs}
            navigate={openRoute}
            onQuickSearch={() => setSearchOpen(true)}
          />
        );
    }
  })();

  return (
    <AppFrame
      bridge={bridge}
      routeName={route.name}
      isAdmin={bootstrap.auth.isAdmin}
      user={bootstrap.auth.user}
      s={s}
      onNavigate={navigate}
    >
      <QuickSearch
        open={searchOpen}
        onOpenChange={setSearchOpen}
        bridge={bridge}
        operations={bootstrap.operations}
        isAdmin={bootstrap.auth.isAdmin}
        s={s}
        blocked={() => applyLocked.current || workspaceBusy()}
        navigate={navigate}
        onGenerate={generateFromTemplate}
      />
      <Suspense fallback={null}>
        {(route.name === "home" || route.name === "operation") && operationTabs.length > 0 && (
          <nav className="workspace-strip" aria-label={s.t("workspace.openOperations")}>
          <div className="workspace-tabs" ref={tabListRef} role="tablist" aria-label={s.t("workspace.openOperations")}>
            {operationTabs.map((tab, index) => {
              const title = s.t(tab.route.operation.titleKey);
              const sameTitleIndex = operationTabs.slice(0, index).filter((item) => s.t(item.route.operation.titleKey) === title).length;
              const label = sameTitleIndex ? `${title} ${sameTitleIndex + 1}` : title;
              return (
                <div className="workspace-tab-item" role="presentation" key={tab.id}>
                  <button id={`workspace-tab-${tab.id}`} type="button" role="tab" aria-controls={`workspace-panel-${tab.id}`} tabIndex={activeOperationTab === tab.id ? 0 : -1} aria-selected={activeOperationTab === tab.id} aria-label={label} onKeyDown={(event) => {
                    if (!["ArrowLeft", "ArrowRight", "Home", "End"].includes(event.key)) return;
                    event.preventDefault();
                    if (applyLocked.current || workspaceBusy()) return;
                    const current = operationTabs.findIndex((item) => item.id === tab.id);
                    const nextIndex = event.key === "Home" ? 0 : event.key === "End" ? operationTabs.length - 1 : (current + (event.key === "ArrowRight" ? 1 : -1) + operationTabs.length) % operationTabs.length;
                    const next = operationTabs[nextIndex];
                    activateOperationTab(next.id);
                    tabListRef.current?.querySelectorAll<HTMLButtonElement>("[role=tab]")[nextIndex]?.focus();
                  }} onClick={() => activateOperationTab(tab.id)}>{label}</button>
                </div>
              );
            })}
          </div>
          {route.name === "operation" && activeOperationTab && (
            <button type="button" className="workspace-tab-close"
              aria-label={s.t("workspace.close", { name: s.t(route.operation.titleKey) })}
              onClick={() => closeOperationTab(activeOperationTab)}>×</button>
          )}
          </nav>
        )}
        {operationTabs.map((tab) => (
          <Activity key={tab.id} mode={route.name === "operation" && activeOperationTab === tab.id ? "visible" : "hidden"}>
            <main className="workspace-panel" aria-label={s.t(tab.route.operation.titleKey)}>
            <div id={`workspace-panel-${tab.id}`} role="tabpanel" aria-labelledby={`workspace-tab-${tab.id}`}>
              <OperationScreen
                bridge={bridge}
                operation={tab.route.operation}
                initialValues={tab.route.initialValues}
                initialPlan={tab.route.initialPlan}
                s={s}
                onBack={() => {
                  if (applyLocked.current || workspaceBusy()) return;
                  setRoute({ name: "home" });
                }}
                onReview={(destination) => {
                  if (activeOperationTabRef.current !== tab.id || applyLocked.current || workspaceBusy()) return;
                  setRoute({ name: "review", destination });
                }}
                acquireApply={() => { if (applyLocked.current) return false; applyLocked.current = true; return true; }}
                releaseApply={() => { applyLocked.current = false; }}
                onPendingChange={(pending, busy) => operationStatus.current.set(tab.id, { pending, busy })}
              />
            </div>
            </main>
          </Activity>
        ))}
        {route.name === "operation" ? null : page}
      </Suspense>
    </AppFrame>
  );
}
