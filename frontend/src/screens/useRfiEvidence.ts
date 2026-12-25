import { useCallback, useEffect, useRef, useState } from "react";
import type { Bridge } from "../lib/bridge";
import { chooseFolder } from "../lib/platform";
import type { RfiDashboardResult } from "../types";

export type RfiSnapshot = RfiDashboardResult & { folder: string };
export const disciplines = ["CIV", "MEC", "ELE", "PRC"] as const;

/** One read-only folder snapshot, shared by Home and RFI status until the user changes. */
export function useRfiEvidence(bridge: Bridge, owner?: string) {
  const [snapshot, setSnapshot] = useState<RfiSnapshot | null>(null);
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState(false);
  const request = useRef(0);

  // biome-ignore lint/correctness/useExhaustiveDependencies: a new owner must drop the previous user's snapshot.
  useEffect(() => {
    setSnapshot(null);
    setBusy(false);
    setFailed(false);
    return () => {
      request.current += 1;
    };
  }, [owner]);

  const scan = useCallback(async () => {
    const current = ++request.current;
    setBusy(true);
    setFailed(false);
    try {
      const selection = await chooseFolder(bridge, "rfi.dashboard", "root");
      if (!selection || current !== request.current) return;
      setSnapshot(null);
      const result = await bridge.call("rfi/dashboard", { selectionId: selection.selectionId });
      if (current === request.current) setSnapshot({ ...result, folder: selection.displayPath });
    } catch {
      if (current === request.current) setFailed(true);
    } finally {
      if (current === request.current) setBusy(false);
    }
  }, [bridge]);

  return { snapshot, busy, failed, scan };
}

export type RfiEvidenceState = ReturnType<typeof useRfiEvidence>;

export function signedByDiscipline(rows: RfiDashboardResult["rows"]) {
  return disciplines.map((discipline) => {
    const own = rows.filter((row) => row.code.includes(`-RFI-${discipline}-`));
    return {
      discipline,
      total: own.length,
      signed: own.filter((row) => row.files.some((file) => file.stage === "signed")).length,
    };
  });
}
