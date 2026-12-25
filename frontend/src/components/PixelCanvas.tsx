import { useEffect, useRef } from "react";
import "./PixelCanvas.css";

type Paint = (context: CanvasRenderingContext2D, width: number, height: number, time: number) => void;

const frameInterval = 70;
const noise = (x: number, y: number) => {
  const value = Math.sin(x * 127.1 + y * 311.7) * 43758.5453;
  return value - Math.floor(value);
};

function useCanvas(paint: Paint) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const latest = useRef(paint);
  latest.current = paint;
  useEffect(() => {
    const element = canvas.current;
    // Layout-free environments have no size observer and nothing to draw.
    if (!element || typeof ResizeObserver === "undefined") return;
    const context = element.getContext("2d");
    if (!context) return;
    const still = window.matchMedia("(prefers-reduced-motion: reduce)");
    let frame = 0;
    let last = 0;
    const draw = (time: number) => {
      const { width, height } = element.getBoundingClientRect();
      const ratio = window.devicePixelRatio || 1;
      const pixelWidth = Math.round(width * ratio);
      const pixelHeight = Math.round(height * ratio);
      if (element.width !== pixelWidth || element.height !== pixelHeight) {
        element.width = pixelWidth;
        element.height = pixelHeight;
      }
      context.setTransform(ratio, 0, 0, ratio, 0, 0);
      context.clearRect(0, 0, width, height);
      latest.current(context, width, height, still.matches ? 0 : time / 1000);
      context.globalAlpha = 1;
    };
    const loop = (time: number) => {
      frame = requestAnimationFrame(loop);
      if (time - last < frameInterval) return;
      last = time;
      draw(time);
    };
    const observer = new ResizeObserver(() => draw(last));
    observer.observe(element);
    frame = requestAnimationFrame(loop);
    return () => {
      cancelAnimationFrame(frame);
      observer.disconnect();
    };
  }, []);
  return canvas;
}

export type PixelSegment = {
  /** CSS custom property name without the leading dashes. */
  color: string;
  size: number;
  /** Share of filled squares, from 0 to 1. */
  fill: number;
};

/** Segment width shows the count; the share of filled squares shows progress. */
export function PixelBar({ segments, active = -1, label, onActive }: {
  segments: PixelSegment[];
  active?: number;
  label: string;
  onActive?: (index: number) => void;
}) {
  const total = segments.reduce((sum, segment) => sum + segment.size, 0);
  const canvas = useCanvas((context, width, height, time) => {
    const styles = getComputedStyle(document.documentElement);
    let left = 0;
    segments.forEach((segment, index) => {
      const right = left + (width * segment.size) / (total || 1);
      const dimmed = active >= 0 && active !== index;
      const color = styles.getPropertyValue(`--${segment.color}`).trim();
      context.fillStyle = color;
      context.globalAlpha = dimmed ? 0.05 : 0.13;
      context.fillRect(left, 0, right - left, height);
      for (let x = Math.ceil(left / 6) * 6; x < right - 3; x += 6) {
        for (let y = 3; y < height - 3; y += 6) {
          const seed = noise(x, y);
          const wave = 0.5 + 0.5 * Math.sin(time * 1.1 + x * 0.035 + y * 0.05 + seed * 2);
          const alpha = seed < segment.fill ? 0.42 + 0.55 * wave : 0.13;
          context.globalAlpha = alpha * (dimmed ? 0.28 : 1);
          context.fillRect(x, y, Math.min(5, right - x - 1), 5);
        }
      }
      context.globalAlpha = dimmed ? 0.25 : 0.95;
      context.strokeStyle = color;
      context.lineWidth = active === index ? 2 : 1;
      context.strokeRect(left + 0.5, 0.5, Math.max(0, right - left - 1), height - 1);
      left = right;
    });
  });
  return (
    <canvas
      ref={canvas}
      className="pixel-bar"
      role="img"
      aria-label={label}
      onPointerMove={(event) => {
        if (!onActive) return;
        const box = event.currentTarget.getBoundingClientRect();
        const position = ((event.clientX - box.left) / box.width) * total;
        let sum = 0;
        onActive(segments.findIndex((segment) => {
          sum += segment.size;
          return sum > position;
        }));
      }}
      onPointerLeave={() => onActive?.(-1)}
    />
  );
}

const glyphs = "RFICIVMECELEPRC";

/** Decorative texture made of the RFI and discipline codes. */
export function CodeTexture() {
  const canvas = useCanvas((context, width, height, time) => {
    context.font = "600 8px ui-monospace, SFMono-Regular, Consolas, monospace";
    context.fillStyle = "#fff";
    for (let y = 10; y < height; y += 9) {
      for (let x = 5; x < width; x += 8) {
        const value =
          Math.sin(x * 0.019 + time * 0.28) +
          Math.sin(y * 0.025 - time * 0.22) +
          Math.sin((x + y) * 0.015 + time * 0.17) +
          0.6 * Math.sin((x - y) * 0.031);
        if (value < 0.15) continue;
        const seed = noise(x, y);
        const glyph = (x * 3 + y * 7 + Math.floor(time * 1.5 + seed * 9)) % glyphs.length;
        context.globalAlpha = value < 0.5 ? 0.95 : 0.3 + 0.5 * seed;
        context.fillText(glyphs[glyph], x, y);
      }
    }
  });
  return (
    <span className="code-texture" aria-hidden="true">
      <canvas ref={canvas} />
    </span>
  );
}
