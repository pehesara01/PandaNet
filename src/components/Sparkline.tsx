import { useEffect, useRef } from "react";
import type { SpeedPoint } from "../state/AppContext";

/**
 * Dual-area live traffic chart (canvas, no deps).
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

    const drawArea = (key: "down" | "up", stroke: string, fillTop: string) => {
      // area
      const grad = ctx.createLinearGradient(0, 0, 0, h);
      grad.addColorStop(0, fillTop);
      grad.addColorStop(1, "rgba(0,0,0,0)");
      ctx.beginPath();
      ctx.moveTo(0, y(history[0]?.[key] ?? 0));
      for (let i = 1; i < n; i++) ctx.lineTo(x(i), y(history[i][key]));
      ctx.lineTo(w, h);
      ctx.lineTo(0, h);
      ctx.closePath();
      ctx.fillStyle = grad;
      ctx.fill();
      // line
      ctx.beginPath();
      ctx.moveTo(0, y(history[0]?.[key] ?? 0));
      for (let i = 1; i < n; i++) ctx.lineTo(x(i), y(history[i][key]));
      ctx.strokeStyle = stroke;
      ctx.lineWidth = 1.8;
      ctx.shadowColor = stroke;
      ctx.shadowBlur = 6;
      ctx.stroke();
      ctx.shadowBlur = 0;
      // end dot
      const lastY = y(history[n - 1]?.[key] ?? 0);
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
