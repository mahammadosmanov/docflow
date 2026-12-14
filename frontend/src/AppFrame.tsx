import {
  FileCheck2,
  Files,
  History,
  LayoutDashboard,
  LibraryBig,
  LoaderCircle,
  RotateCcw,
  Settings,
  UserRoundCog,
} from "lucide-react";
import {
  type ReactNode,
  useState,
} from "react";
import {
  type Strings,
} from "./i18n";
import {
  type Bridge,
} from "./lib/bridge";
import {
  chooseFolder,
} from "./lib/platform";
import {
  type AppUser,
} from "./types";
import {
  Route,
  humanError,
} from "./helpers";
import "./screens/HomeScreen";
import "./screens/OperationScreen";
import "./screens/SettingsScreen";
import { UpdateNotice } from "./components/UpdateNotice";

export function AppFrame({
  bridge,
  routeName,
  isAdmin,
  user,
  s,
  onNavigate,
  children,
}: {
  bridge: Bridge;
  routeName: Route["name"];
  isAdmin: boolean;
  user: AppUser | null;
  s: Strings;
  onNavigate: (route: Route) => void;
  children: ReactNode;
}) {
  const [reviewError, setReviewError] = useState("");
  const [openingReview, setOpeningReview] = useState(false);
  const workspaceActive = routeName === "home" || routeName === "operation";
  const navigate = (next: Route) => {
    setReviewError("");
    onNavigate(next);
  };
  const openReview = async () => {
    setOpeningReview(true);
    setReviewError("");
    try {
      const destination = await chooseFolder(bridge, "rfi.review", "destination");
      if (destination) navigate({ name: "review", destination });
    } catch (error) {
      setReviewError(humanError(error, s));
    } finally {
      setOpeningReview(false);
    }
  };
  const profileName = user?.display || user?.email || "";

  return (
    <div className="app-frame">
      <aside className="app-rail">
        <div className="app-brand">
          <span className="app-brand-mark">
            <Files aria-hidden="true" />
          </span>
          <span>DocFlow</span>
        </div>
        <nav className="app-navigation" aria-label={s.t("app.title")}>
          <div className="app-nav-group">
            <button
              type="button"
              aria-label={s.t("home.title")}
              title={s.t("home.title")}
              className={`app-nav-item ${workspaceActive ? "active" : ""}`}
              aria-current={workspaceActive ? "page" : undefined}
              onClick={() => navigate({ name: "home" })}
            >
              <Files aria-hidden="true" />
              <span>{s.t("home.title")}</span>
            </button>
            <button
              type="button"
              className={`app-nav-item ${routeName === "rfiDashboard" ? "active" : ""}`}
              aria-label={s.t("nav.rfiDashboard")}
              title={s.t("nav.rfiDashboard")}
              aria-current={routeName === "rfiDashboard" ? "page" : undefined}
              onClick={() => navigate({ name: "rfiDashboard" })}
            >
              <LayoutDashboard aria-hidden="true" />
              <span>{s.t("nav.rfiDashboard")}</span>
            </button>
            <button
              type="button"
              aria-label={s.t("action.review")}
              title={s.t("action.review")}
              className={`app-nav-item ${routeName === "review" ? "active" : ""}`}
              aria-current={routeName === "review" ? "page" : undefined}
              aria-busy={openingReview}
              disabled={openingReview}
              onClick={() => void openReview()}
            >
              <FileCheck2 aria-hidden="true" />
              <span>{s.t("action.review")}</span>
            </button>
            <button
              type="button"
              className={`app-nav-item ${routeName === "templates" ? "active" : ""}`}
              aria-label={s.t("templates.title")}
              title={s.t("templates.title")}
              aria-current={routeName === "templates" ? "page" : undefined}
              onClick={() => navigate({ name: "templates" })}
            >
              <LibraryBig aria-hidden="true" />
              <span>{s.t("templates.title")}</span>
            </button>
            <button
              type="button"
              className={`app-nav-item ${routeName === "history" ? "active" : ""}`}
              aria-label={s.t("action.history")}
              title={s.t("action.history")}
              aria-current={routeName === "history" ? "page" : undefined}
              onClick={() => navigate({ name: "history" })}
            >
              <History aria-hidden="true" />
              <span>{s.t("action.history")}</span>
            </button>
            <button
              type="button"
              className={`app-nav-item ${routeName === "recovery" ? "active" : ""}`}
              aria-current={routeName === "recovery" ? "page" : undefined}
              aria-label={s.t("recovery.title")}
              title={s.t("recovery.title")}
              onClick={() => navigate({ name: "recovery" })}
            >
              <RotateCcw aria-hidden="true" />
              <span>{s.t("recovery.title")}</span>
            </button>
          </div>
          <div className="app-nav-divider" />
          <div className="app-nav-group">
            <button
              type="button"
              className={`app-nav-item ${routeName === "settings" ? "active" : ""}`}
              aria-current={routeName === "settings" ? "page" : undefined}
              aria-label={s.t("prefs.title")}
              title={s.t("prefs.title")}
              onClick={() => navigate({ name: "settings", back: "home" })}
            >
              <Settings aria-hidden="true" />
              <span>{s.t("prefs.title")}</span>
            </button>
            {isAdmin && (
              <button
                type="button"
                className={`app-nav-item ${routeName === "admin" ? "active" : ""}`}
                aria-current={routeName === "admin" ? "page" : undefined}
                onClick={() => navigate({ name: "admin" })}
                aria-label={s.t("action.admin")}
                title={s.t("action.admin")}
              >
                <UserRoundCog aria-hidden="true" />
                <span>{s.t("action.admin")}</span>
              </button>
            )}
          </div>
        </nav>
        {reviewError && (
          <div className="app-nav-error" role="alert">
            {reviewError}
          </div>
        )}
        <div className="app-profile">
          <span className="app-profile-avatar" aria-hidden="true">
            {profileName.slice(0, 1).toLocaleUpperCase()}
          </span>
          <span className="app-profile-copy">
            <strong>{profileName}</strong>
            <small>{user?.email}</small>
          </span>
        </div>
      </aside>
      <div className="app-frame-content">
        <UpdateNotice bridge={bridge} s={s} />
        {children}
      </div>
    </div>
  );
}

export function Splash() {
  return (
    <div className="splash">
      <div className="brand-mark">
        <Files />
      </div>
      <strong>DocFlow</strong>
      <LoaderCircle className="spin muted" size={18} />
    </div>
  );
}
