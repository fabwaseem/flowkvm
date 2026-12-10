"use client";

import { useEffect } from "react";
import Lenis from "lenis";

// Smooth scrolling for the whole page (as on the FireVoice site). Off when the system asks for reduced motion.
export function SmoothScroll() {
  useEffect(() => {
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    const lenis = new Lenis({ lerp: 0.11, smoothWheel: true, autoRaf: true, anchors: { offset: -88 } });
    return () => lenis.destroy();
  }, []);
  return null;
}
