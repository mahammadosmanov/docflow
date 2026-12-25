import { FlaskConical, LoaderCircle } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { Notice } from "../components/feedback";
import { Button } from "../components/ui";
import { humanError } from "../helpers";
import type { Strings } from "../i18n";
import type { Bridge } from "../lib/bridge";
import { safePngThumbnail } from "../plan/SignedPageComparison";
import type { ProgressEvent, SelfTestCheck, SelfTestState } from "../types";
import "./ReleaseTest.css";

const order: SelfTestCheck["status"][] = ["failed", "passed", "skipped"];

/** Proves that this webview draws the same kind of picture as the scan previews. */
async function imageShows(source: string | null): Promise<boolean> {
  const safe = safePngThumbnail(source);
  if (!safe) return false;
  const image = new Image();
  image.src = safe;
  try {
    await image.decode();
    return image.naturalWidth > 0;
  } catch {
    return false;
  }
}

/** The one-click release test. With `quiet` it hides once this version has passed. */
export function ReleaseTest({ bridge, s, quiet = false }: {
  bridge: Bridge;
  s: Strings;
  quiet?: boolean;
}) {
  const [state, setState] = useState<SelfTestState | null>(null);
  const [progress, setProgress] = useState<ProgressEvent | null>(null);
  const [busy, setBusy] = useState(false);
  const [finished, setFinished] = useState(false);
  const [error, setError] = useState("");
  const mounted = useRef(true);

  const refresh = useCallback(async () => {
    try {
      const next = await bridge.call("selfTest/status");
      if (mounted.current) setState(next);
    } catch (reason) {
      if (mounted.current && !quiet) setError(humanError(reason, s));
    }
  }, [bridge, quiet, s]);
  useEffect(() => {
    mounted.current = true;
    void refresh();
    return () => {
      mounted.current = false;
    };
  }, [refresh]);
  // The test continues when the user leaves this screen, so follow it after a return.
  const elsewhere = !busy && (state?.running ?? false);
  useEffect(() => {
    if (!elsewhere) return;
    const timer = window.setInterval(() => void refresh(), 3_000);
    return () => window.clearInterval(timer);
  }, [elsewhere, refresh]);

  const run = async () => {
    setBusy(true);
    setError("");
    setProgress(null);
    try {
      const result = await bridge.call("selfTest/run", undefined, (event) => {
        if (mounted.current) setProgress(event);
      });
      const next = await bridge.call("selfTest/submit", {
        runId: result.report.runId,
        screen: {
          imageShown: await imageShows(result.identityImage),
          width: Math.round(window.innerWidth),
          height: Math.round(window.innerHeight),
          scale: window.devicePixelRatio || 1,
        },
      });
      if (!mounted.current) return;
      setState(next);
      setFinished(true);
    } catch (reason) {
      if (mounted.current) setError(humanError(reason, s));
    } finally {
      if (mounted.current) setBusy(false);
    }
  };

  if (!state) return error ? <Notice kind="error">{error}</Notice> : null;
  const running = busy || elsewhere;
  const report = state.report?.version === state.version ? state.report : null;
  const failed = report?.checks.filter((check) => check.status === "failed").length ?? 0;
  const passed = report?.checks.filter((check) => check.status === "passed").length ?? 0;
  if (quiet && !finished && !running && report?.uploaded && failed === 0) return null;

  const name = (id: string) => s.t(`selfTest.check.${id}`);
  const message = running
    ? progress?.subject
      ? s.t("selfTest.running", { done: progress.done + 1, total: progress.total, name: name(progress.subject) })
      : s.t("selfTest.runningPlain")
    : !report
      ? s.t("selfTest.missing", { version: state.version })
      : failed
        ? s.t("selfTest.failed", { version: report.version, failed, passed })
        : s.t("selfTest.passed", { version: report.version, passed });
  return (
    <section className="release-test" aria-label={s.t("selfTest.title")}>
      <div className="release-test-head">
        <div>
          <strong>{s.t("selfTest.title")}</strong>
          <p role="status">{message}</p>
          {report && !running && (
            <p>{s.t(report.uploaded ? "selfTest.sent" : "selfTest.notSent")}</p>
          )}
          {!report && !running && <p>{s.t("selfTest.help")}</p>}
        </div>
        <Button
          variant={report ? "secondary" : "primary"}
          icon={running ? <LoaderCircle className="spin" /> : <FlaskConical />}
          disabled={running}
          onClick={() => void run()}
        >
          {s.t(report ? "selfTest.again" : "selfTest.start")}
        </Button>
      </div>
      {error && <Notice kind="error">{error}</Notice>}
      {report && !running && (
        <details open={failed > 0}>
          <summary>{s.t("selfTest.results", { count: report.checks.length })}</summary>
          <ul>
            {[...report.checks]
              .sort((left, right) => order.indexOf(left.status) - order.indexOf(right.status))
              .map((check) => (
                <li key={check.id} data-status={check.status}>
                  <span>{name(check.id)}</span>
                  <b>{s.t(`selfTest.status.${check.status}`)}</b>
                  {check.status === "failed" && <small>{check.detail}</small>}
                </li>
              ))}
          </ul>
        </details>
      )}
    </section>
  );
}
