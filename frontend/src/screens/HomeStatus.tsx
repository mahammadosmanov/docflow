import { FolderOpen } from "lucide-react";
import { useState } from "react";
import { PixelBar } from "../components/PixelCanvas";
import { Button } from "../components/ui";
import type { Strings } from "../i18n";
import { type RfiEvidenceState, signedByDiscipline } from "./useRfiEvidence";
import "./HomeStatus.css";

export function HomeStatus({ evidence, s, onOpen }: {
  evidence: RfiEvidenceState;
  s: Strings;
  onOpen: () => void;
}) {
  const [active, setActive] = useState(-1);
  const { snapshot, busy, failed, scan } = evidence;
  if (!snapshot) {
    return (
      <section className="home-status home-status-empty" aria-label={s.t("dashboard.title")}>
        <div>
          <strong>{s.t("dashboard.title")}</strong>
          <p role={failed ? "alert" : "status"}>
            {s.t(failed ? "dashboard.failed" : busy ? "dashboard.loading" : "home.status.empty")}
          </p>
        </div>
        <Button variant="secondary" icon={<FolderOpen />} disabled={busy} onClick={() => void scan()}>
          {s.t("dashboard.choose")}
        </Button>
      </section>
    );
  }
  const groups = signedByDiscipline(snapshot.rows);
  const total = groups.reduce((sum, group) => sum + group.total, 0);
  const signed = groups.reduce((sum, group) => sum + group.signed, 0);
  const current = groups[active];
  return (
    <section className="home-status" aria-label={s.t("dashboard.title")}>
      <div className="home-status-head">
        <p className="home-status-total">
          <strong>{signed} / {total}</strong> <span>{s.t("home.status.signed")}</span>
        </p>
        <Button variant="secondary" onClick={onOpen}>{s.t("home.status.open")}</Button>
      </div>
      <p className="home-status-detail">
        {current
          ? s.t("home.status.detail", {
              discipline: current.discipline,
              signed: current.signed,
              open: current.total - current.signed,
            })
          : s.t(snapshot.partial ? "dashboard.partial" : "home.status.hint")}
      </p>
      {total > 0 && (
        <PixelBar
          label={s.t("home.status.bar")}
          active={active}
          onActive={setActive}
          segments={groups.map((group) => ({
            color: group.discipline.toLowerCase(),
            size: group.total,
            fill: group.total ? group.signed / group.total : 0,
          }))}
        />
      )}
      <ul className="discipline-legend">
        {groups.map((group) => (
          <li key={group.discipline}>
            <i className="discipline-chip" data-discipline={group.discipline} aria-hidden="true" />
            <span>{group.discipline}</span>
            <span className="muted">{group.signed} / {group.total}</span>
          </li>
        ))}
      </ul>
    </section>
  );
}
