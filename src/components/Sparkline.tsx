import { useEffect, useRef } from "react";
import type { SpeedPoint } from "../state/AppContext";

/**
 * Dual-area live traffic chart (canvas, no deps).
 * v1.3: smooth Catmull-Rom spline rendering + rounded caps + soft glow —
 * the chart now flows instead of zig-zagging.
 */
export default function Sparkline({
  history,
  height = 168,
}: {
  history: SpeedPoint[];
  height?: number;
}) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const parent = canvas.parentElement;
    if (!parent) return;

    const dpr = window.devicePixelRatio || 1;
    const w = parent.clientWidth;
    const h = height;
    canvas.width = Math.max(1, Math.floor(w * dpr));
    canvas.height = Math.max(1, Math.floor(h * dpr));
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, w, h);

    const maxVal = Math.max(
      1024 * 64,
      ...history.map((p) => Math.max(p.down, p.up)),
    );
    const n = history.length;
    const x = (i: number) => (i / Math.max(1, n - 1)) * w;
    const y = (v: number) => h - 8 - (v / maxVal) * (h - 26);

    // grid lines
    ctx.strokeStyle = "rgba(255,255,255,0.05)";
    ctx.lineWidth = 1;
    for (let g = 1; g <= 3; g++) {
      const gy = 8 + ((h - 16) / 4) * g;
      ctx.beginPath();
      ctx.moveTo(0, gy);
      ctx.lineTo(w, gy);
      ctx.stroke();
    }

    // Catmull-Rom spline through the points, drawn as beziers
    const splinePath = (key: "down" | "up") => {
      const pts = history.map((p, i) => ({ px: x(i), py: y(p[key]) }));
      if (pts.length < 2) return;
      ctx.beginPath();
      ctx.moveTo(pts[0].px, pts[0].py);
      for (let i = 0; i < pts.length - 1; i++) {
        const p0 = pts[Math.max(0, i - 1)];
        const p1 = pts[i];
        const p2 = pts[i + 1];
        const p3 = pts[Math.min(pts.length - 1, i + 2)];
        // Catmull-Rom -> cubic bezier control points
        const c1x = p1.px + (p2.px - p0.px) / 6;
        const c1y = p1.py + (p2.py - p0.py) / 6;
        const c2x = p2.px - (p3.px - p1.px) / 6;
        const c2y = p2.py - (p3.py - p1.py) / 6;
        ctx.bezierCurveTo(c1x, c1y, c2x, c2y, p2.px, p2.py);
      }
    };

    const drawArea = (key: "down" | "up", stroke: string, fillTop: string) => {
      // area under the smooth curve
      splinePath(key);
      ctx.lineTo(w, h);
      ctx.lineTo(0, h);
      ctx.closePath();
      const grad = ctx.createLinearGradient(0, 0, 0, h);
      grad.addColorStop(0, fillTop);
      grad.addColorStop(1, "rgba(0,0,0,0)");
      ctx.fillStyle = grad;
      ctx.fill();
      // the smooth line itself
      splinePath(key);
      ctx.strokeStyle = stroke;
      ctx.lineWidth = 2;
      ctx.lineJoin = "round";
      ctx.lineCap = "round";
      ctx.shadowColor = stroke;
      ctx.shadowBlur = 8;
      ctx.stroke();
      ctx.shadowBlur = 0;
      // end dot with halo
      const lastY = y(history[n - 1]?.[key] ?? 0);
      ctx.beginPath();
      ctx.arc(w - 1.5, lastY, 5.5, 0, Math.PI * 2);
      ctx.fillStyle = fillTop.replace(/0\.\d+\)/, "0.25)");
      ctx.fill();
      ctx.beginPath();
      ctx.arc(w - 1.5, lastY, 2.6, 0, Math.PI * 2);
      ctx.fillStyle = stroke;
      ctx.fill();
    };

    drawArea("up", "#38bdf8", "rgba(56,189,248,0.10)");
    drawArea("down", "#3b82f6", "rgba(59,130,246,0.16)");
  }, [history, height]);

  return (
    <div className="traffic-canvas-wrap" style={{ height }}>
      <canvas ref={canvasRef} />
    </div>
  );
}
