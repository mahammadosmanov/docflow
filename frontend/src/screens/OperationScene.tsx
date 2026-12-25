import { type ReactNode, useEffect, useState } from "react";
import type { Strings } from "../i18n";
import { disciplines } from "./useRfiEvidence";
import "./OperationScene.css";

type Slot = { kind: "tray" | "book"; label: string; color?: string };
type Machine = "reader" | "press" | "printer" | "turntable";
type Scene = { inputs: Slot[]; machine: Machine; outputs: Slot[] };
export type SceneMode = "idle" | "reading" | "applying" | "done";

const tray = (label: string, color?: string): Slot => ({ kind: "tray", label, color });
const book = (label: string): Slot => ({ kind: "book", label });
const disciplineTrays = disciplines.map((code) => tray(code, code.toLowerCase()));

const scenes: Record<string, Scene> = {
  "rfi.process_scans_fast_covers": {
    inputs: [tray("scene.scans")], machine: "reader", outputs: [...disciplineTrays, tray("scene.review")],
  },
  "rfi.group_files": { inputs: [tray("scene.files")], machine: "reader", outputs: disciplineTrays },
  "rfi.log_add": { inputs: [tray("scene.request")], machine: "press", outputs: [book("scene.log")] },
  "rfi.follow_up_sync": { inputs: [book("scene.log")], machine: "reader", outputs: [book("scene.followUp")] },
  "rfi.generate_concrete_documents": {
    inputs: [book("scene.log"), book("scene.followUp"), tray("scene.template")],
    machine: "press",
    outputs: [tray("scene.documents", "accent")],
  },
  "files.batch_print": { inputs: [tray("scene.queue")], machine: "printer", outputs: [tray("scene.printed")] },
  "rfi.stage_signed_first_pages": {
    inputs: [tray("scene.signed"), tray("scene.archive")], machine: "reader", outputs: [tray("scene.review", "accent")],
  },
  "rfi.normalize_pdf_orientation": {
    inputs: [tray("scene.rfiSystem")], machine: "turntable", outputs: [tray("scene.review", "accent")],
  },
  "templates.generate_document": {
    inputs: [book("scene.log"), tray("scene.template")], machine: "press", outputs: [tray("scene.documents", "accent")],
  },
};

const sheetCount = 6;
type Point = readonly [number, number];
const point = (x: number, y: number, z = 0): Point => [(x - y) * 30, (x + y) * 17.3 - z * 34];
const line = "var(--line-strong)";

function Face({ points, fill, stroke = line, dash, opacity }: {
  points: Point[]; fill: string; stroke?: string; dash?: string; opacity?: number;
}) {
  return (
    <polygon points={points.map(([x, y]) => `${x.toFixed(1)},${y.toFixed(1)}`).join(" ")} fill={fill}
      stroke={stroke} strokeLinejoin="round" strokeDasharray={dash} fillOpacity={opacity} />
  );
}

const flat = (x: number, y: number, z: number, a: number, b: number) =>
  [point(x, y, z), point(x + a, y, z), point(x + a, y + b, z), point(x, y + b, z)];

function Box({ at: [x, y, z], size: [a, b, h], stroke }: {
  at: [number, number, number]; size: [number, number, number]; stroke?: string;
}) {
  return (
    <>
      <Face fill="var(--face-front)" stroke={stroke}
        points={[point(x, y + b, z), point(x + a, y + b, z), point(x + a, y + b, z + h), point(x, y + b, z + h)]} />
      <Face fill="var(--face-side)" stroke={stroke}
        points={[point(x + a, y, z), point(x + a, y + b, z), point(x + a, y + b, z + h), point(x + a, y, z + h)]} />
      <Face fill="var(--face-top)" stroke={stroke} points={flat(x, y, z + h, a, b)} />
    </>
  );
}

function Line({ from, to, stroke = line, dash, width }: {
  from: Point; to: Point; stroke?: string; dash?: string; width?: number;
}) {
  return <line x1={from[0]} y1={from[1]} x2={to[0]} y2={to[1]} stroke={stroke} strokeDasharray={dash} strokeWidth={width} />;
}

function Sheet({ x, y, z, stroke = line }: { x: number; y: number; z: number; stroke?: string }) {
  return (
    <>
      <Face fill="var(--face-top)" stroke={stroke} points={flat(x, y, z, 1.7, 1.02)} />
      {[0.25, 0.5, 0.75].map((row) => (
        <Line key={row} from={point(x + 0.22, y + row, z)} to={point(x + (row === 0.25 ? 0.85 : 1.4), y + row, z)} stroke={stroke} />
      ))}
    </>
  );
}

function Book({ x, y, depth, filled }: { x: number; y: number; depth: number; filled: number }) {
  return (
    <>
      <Box at={[x, y, 0]} size={[2.7, depth, 0.3]} />
      {Array.from({ length: 20 }, (_, index) => index).map((cell) => {
        const header = cell < 5;
        const on = !header && cell - 5 < filled * 15;
        return (
          <Face key={cell} opacity={on ? 0.75 : 1}
            fill={header ? "var(--face-side)" : on ? "var(--accent)" : "none"}
            points={flat(x + (cell % 5) * 0.54, y + (Math.floor(cell / 5) * depth) / 4, 0.3, 0.54, depth / 4)} />
        );
      })}
    </>
  );
}

function MachineView({ kind, live, time, children }: {
  kind: Machine; live: boolean; time: number; children: ReactNode;
}) {
  const active = live ? "var(--accent)" : line;
  if (kind === "press") {
    const head = live ? 0.75 + Math.abs(Math.sin(time * 4)) * 0.65 : 1.35;
    return (
      <>
        <Box at={[4.1, 2.2, 0]} size={[1.9, 3.1, 0.3]} />
        {children}
        <Box at={[4.7, 2.2, 0.3]} size={[0.5, 0.35, 2.2]} />
        <Box at={[4.45, 3.05, head]} size={[1.05, 1.4, 0.4]} stroke={active} />
        <Box at={[4.7, 4.95, 0.3]} size={[0.5, 0.35, 2.2]} />
        <Box at={[4.7, 2.2, 2.5]} size={[0.5, 3.1, 0.3]} />
      </>
    );
  }
  if (kind === "printer") {
    return (
      <>
        {children}
        <Box at={[3.9, 2.15, 0]} size={[2.1, 3.2, 1.5]} />
        <Face fill="var(--bg)" stroke={active}
          points={[point(6, 2.6, 0.55), point(6, 4.9, 0.55), point(6, 4.9, 0.8), point(6, 2.6, 0.8)]} />
        <Sheet x={4.1} y={3.2} z={1.75} />
      </>
    );
  }
  if (kind === "turntable") {
    const angle = live ? time * 2 : 0.6;
    const disc = (z: number) =>
      Array.from({ length: 40 }, (_, index) =>
        point(5 + 1.65 * Math.cos(index * 0.157), 3.75 + 1.65 * Math.sin(index * 0.157), z));
    const page = [[-0.85, -0.5], [0.85, -0.5], [0.85, 0.5], [-0.85, 0.5]].map(([x, y]) =>
      point(5 + x * Math.cos(angle) - y * Math.sin(angle), 3.75 + x * Math.sin(angle) + y * Math.cos(angle), 0.6));
    return (
      <>
        <Face fill="var(--face-side)" points={disc(0)} />
        <Face fill="var(--face-top)" stroke={active} points={disc(0.35)} />
        {children}
        <Face fill="var(--face-front)" stroke={active} points={page} />
      </>
    );
  }
  const beam = live ? 3.6 + Math.sin(time * 3) : 3.75;
  return (
    <>
      <Box at={[4.5, 2.1, 0]} size={[0.65, 0.4, 2.1]} />
      {children}
      <Face fill={live ? "var(--accent)" : "none"} stroke={active} dash="3 4" opacity={0.1}
        points={[point(4.82, 2.5, 0.05), point(4.82, 5, 0.05), point(4.82, 5, 2), point(4.82, 2.5, 2)]} />
      <Line from={point(4.82, beam, 0.05)} to={point(4.82, beam, 2)} stroke={active} width={2} />
      <Box at={[4.5, 5, 0]} size={[0.65, 0.4, 2.1]} />
      <Box at={[4.5, 2.1, 2.1]} size={[0.65, 3.3, 0.38]} stroke={active} />
    </>
  );
}

function slots(count: number) {
  const depth = Math.min(2.3, 6.8 / count - 0.25);
  const gap = (7.5 - count * depth) / (count + 1);
  return Array.from({ length: count }, (_, index) => ({ y: gap + index * (depth + gap), depth }));
}

function useClock(running: boolean) {
  const [time, setTime] = useState(0);
  useEffect(() => {
    if (!running || window.matchMedia?.("(prefers-reduced-motion: reduce)").matches) return;
    const timer = window.setInterval(() => {
      if (!document.hidden) setTime((value) => value + 0.07);
    }, 70);
    return () => window.clearInterval(timer);
  }, [running]);
  return time;
}

/** The scan form can change where files go; show the chosen target. */
function sceneFor(operationId: string, values?: Record<string, unknown>): Scene | undefined {
  const scene = scenes[operationId];
  if (operationId === "rfi.process_scans_fast_covers" && values?.organize_into_rfi_folders === false) {
    return { ...scene, outputs: [tray("scene.folder", "accent"), tray("scene.review")] };
  }
  return scene;
}

/**
 * Illustrates one operation. Sheets reach the output only while an approved plan
 * is applied, following its reported progress; the surrounding text has the real counts.
 */
export function OperationScene({ operationId, values, mode, fraction = 0, s }: {
  operationId: string;
  values?: Record<string, unknown>;
  mode: SceneMode;
  fraction?: number;
  s: Strings;
}) {
  const live = mode === "reading" || mode === "applying";
  const time = useClock(live);
  const scene = sceneFor(operationId, values);
  if (!scene) return null;
  const { inputs, machine, outputs } = scene;
  const inputSlots = slots(inputs.length);
  const outputSlots = slots(outputs.length);
  const share = mode === "done" ? 1 : mode === "applying" ? Math.min(1, Math.max(0, fraction)) : 0;
  const delivered = Math.floor(share * sheetCount);
  const keeps = values?.keep_original !== false;
  const waiting = keeps ? sheetCount : sheetCount - delivered;
  const name = (slot: Slot) => (slot.label.startsWith("scene.") ? s.t(slot.label) : slot.label);
  const color = (slot: Slot) => (slot.color ? `var(--${slot.color})` : line);

  const cycle = live ? (time * 0.45) % 1 : 0;
  // While reading, sheets pass the machine and return; nothing is written yet.
  const travel = mode === "reading" ? (cycle < 0.5 ? cycle : 1 - cycle) : cycle;
  const target = delivered % outputs.length;
  const turn = Math.max(0, (travel - 0.6) * 2.5);
  const source = inputSlots[Math.floor(time * 0.45) % inputs.length];
  const start = Math.min(1, travel * 2.4);
  const movingX = 1 + travel * 6.6;
  const movingY =
    (source.y + source.depth / 2) * (1 - start) +
    (3.75 * (1 - turn) + (outputSlots[target].y + outputSlots[target].depth / 2) * turn) * start;
  const inside = machine === "printer" && movingX > 3.3 && movingX < 5.7;
  const moving = live && travel > 0.02 && !inside && (mode === "reading" || share < 1) && (
    <Sheet x={movingX} y={movingY - 0.51} z={0.9 + Math.sin(travel * Math.PI) * 0.4}
      stroke={movingX > 4.3 && mode === "applying" ? color(outputs[target]) : "var(--text)"} />
  );

  return (
    <div className="operation-scene" aria-hidden="true">
      <svg viewBox="-310 -80 690 410" fontSize={19} focusable="false" role="presentation">
        <Box at={[0, 0, -0.45]} size={[11, 7.5, 0.45]} />
        {inputs.map((slot, index) => {
          const { y, depth } = inputSlots[index];
          const label = point(-0.3, y + depth / 2);
          return (
            <g key={slot.label}>
              {slot.kind === "book" ? <Book x={0.6} y={y} depth={depth} filled={0} /> : (
                <>
                  <Box at={[0.6, y, 0]} size={[2.5, depth, 0.18]} />
                  {Array.from({ length: waiting }, (_, sheet) => sheet).map((sheet) => (
                    <Sheet key={sheet} x={0.95} y={y + (depth - 1.02) / 2} z={0.25 + sheet * 0.13} />
                  ))}
                </>
              )}
              <text x={label[0]} y={label[1] + 3} textAnchor="end">{name(slot)}</text>
            </g>
          );
        })}
        <Line from={point(3.4, 3.75)} to={point(7.1, 3.75)} stroke={live ? "var(--accent)" : line} dash="6 5" />
        <MachineView kind={machine} live={live} time={time}>{movingX < 4.5 && moving}</MachineView>
        {outputs.map((slot, index) => {
          const { y, depth } = outputSlots[index];
          const label = point(11.95, y + depth / 2);
          const sheets = Array.from({ length: delivered }, (_, sheet) => sheet)
            .filter((sheet) => sheet % outputs.length === index);
          return (
            <g key={slot.label}>
              {slot.kind === "book" ? <Book x={7.4} y={y} depth={depth} filled={share} /> : (
                <>
                  <Box at={[7.4, y, 0]} size={[2.7, depth, 0.22]} stroke={color(slot)} />
                  {sheets.map((sheet, level) => (
                    <Sheet key={sheet} x={7.7} y={y + (depth - 1.02) / 2} z={0.3 + level * 0.13} stroke={color(slot)} />
                  ))}
                </>
              )}
              <text x={label[0]} y={label[1] + 3}>{name(slot)}</text>
            </g>
          );
        })}
        {movingX >= 4.5 && moving}
      </svg>
    </div>
  );
}
