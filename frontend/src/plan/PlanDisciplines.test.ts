import { expect, it } from "vitest";
import type { Plan } from "../types";
import { planDisciplines } from "./PlanDisciplines";

const plan = (dst: string[]) => ({
  planId: "p", opId: "x", warnings: [], meta: {},
  steps: dst.map((path) => ({ kind: "copy", src: "scan.pdf", dst: path, noteKey: "", meta: {} })),
}) as unknown as Plan;

it("counts included editor rows and keeps unread rows visible", () => {
  expect(planDisciplines(plan([]), [
    { rfiCode: "AZE-SUN-INT-QMS-RFI-CIV-1260" },
    { rfiNo: "CIV-1261" },
    { rfiCode: "", sourceFile: "scan.pdf" },
    { rfiCode: "AZE-SUN-INT-QMS-RFI-MEC-0700", enabled: false },
  ])).toEqual({ counts: [{ discipline: "CIV", count: 2 }], unnamed: 1 });
});

it("falls back to planned destinations and ignores similar text", () => {
  expect(planDisciplines(plan(["/out/ELE/AZE-SUN-INT-QMS-RFI-ELE-0318.pdf", "/out/XCIV-12.pdf"]))).toEqual({
    counts: [{ discipline: "ELE", count: 1 }], unnamed: 1,
  });
});
