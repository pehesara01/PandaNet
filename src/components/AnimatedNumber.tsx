import { useEffect, useRef, useState } from "react";

/**
 * Smoothly tweens between numeric values with requestAnimationFrame —
 * gives stat readouts a "speedometer" feel instead of harsh jumps.
 */
export default function AnimatedNumber({
  value,
  format,
  duration = 320,
  className,
}: {
  value: number;
  format: (v: number) => string;
  duration?: number;
  className?: string;
}) {
  const [display, setDisplay] = useState(value);
  const [animating, setAnimating] = useState(false);
  const fromRef = useRef(value);
  const startRef = useRef(0);
  const rafRef = useRef<number>(0);

  useEffect(() => {
    // ignore meaningless micro-jitters (< 0.5% change) to avoid noise
    if (Math.abs(value - fromRef.current) < Math.max(0.5, fromRef.current * 0.005) && value !== 0 && fromRef.current !== 0) {
      fromRef.current = value;
      setDisplay(value);
      return;
    }
    const from = fromRef.current;
    if (from === value) return;
    startRef.current = performance.now();
    setAnimating(true);

    const tick = (now: number) => {
      const t = Math.min(1, (now - startRef.current) / duration);
      // ease-out cubic
      const e = 1 - Math.pow(1 - t, 3);
      const v = from + (value - from) * e;
      setDisplay(v);
      if (t < 1) {
        rafRef.current = requestAnimationFrame(tick);
      } else {
        fromRef.current = value;
        setAnimating(false);
      }
    };
    rafRef.current = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(rafRef.current);
  }, [value, duration]);

  return (
    <span className={className ? `${className}${animating ? " animating" : ""}` : animating ? "animating" : undefined}>
      {format(display)}
    </span>
  );
}
