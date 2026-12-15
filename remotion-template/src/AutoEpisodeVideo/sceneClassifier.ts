import { SlideItem } from "./types";

export type SceneArchetype =
  | "hook-list"
  | "comparison-vs"
  | "node-pipeline"
  | "metric-flow"
  | "code-terminal"
  | "outro-synthesis";

const COMPARISON_REGEX =
  /\b(vs\.?|versus|so sánh|so với|đánh đổi|đối lập|ưu\s*&\s*nhược|trước\s*vs\s*sau|trade-?off|hay là)\b/i;

const METRIC_REGEX =
  /(\b\d+(?:[.,]\d+)?\s*(%|x\b|lần|ms|s\b|gb|mb|kb|triệu|tỷ|nghìn)\b|\b\d+\/\d+\b)/i;

export function hasMetricCue(slide: SlideItem): boolean {
  if (METRIC_REGEX.test(slide.heading)) return true;
  return slide.bullets.some((b) => METRIC_REGEX.test(b));
}

export function extractPrimaryMetric(text: string): string | null {
  const match = text.match(METRIC_REGEX);
  return match ? match[0].trim() : null;
}

export function hasComparisonCue(slide: SlideItem): boolean {
  if (COMPARISON_REGEX.test(slide.heading)) return true;
  if (slide.bullets.length >= 2 && slide.bullets.some((b) => /\bvs\.?\b|đối lập|trái ngược/i.test(b))) {
    return true;
  }
  return false;
}

/**
 * Splits a bullet like "Cloudflare Pingora: Giảm 70% CPU" into { label, body }.
 */
export function splitLabelBody(bullet: string): { label: string | null; body: string } {
  const idx = bullet.indexOf(":");
  if (idx > 1 && idx <= 34 && idx < bullet.length - 3) {
    return {
      label: bullet.slice(0, idx).trim(),
      body: bullet.slice(idx + 1).trim(),
    };
  }
  return { label: null, body: bullet.trim() };
}

/**
 * Assigns a visual archetype to every slide in an episode automatically,
 * ensuring strong visual diversity and preventing consecutive duplicate layouts.
 */
export function classifySlides(slides: SlideItem[]): SceneArchetype[] {
  const total = slides.length;
  const result: SceneArchetype[] = [];

  for (let i = 0; i < total; i++) {
    const slide = slides[i];
    const hasCode = Boolean(slide.codeSnippet && slide.codeSnippet.trim().length > 0);
    const prev = i > 0 ? result[i - 1] : null;

    let chosen: SceneArchetype;

    if (hasCode) {
      chosen = "code-terminal";
    } else if (i === 0) {
      chosen = "hook-list";
    } else if (total > 1 && i === total - 1) {
      chosen = "outro-synthesis";
    } else if (hasComparisonCue(slide) && prev !== "comparison-vs") {
      chosen = "comparison-vs";
    } else if (hasMetricCue(slide) && prev !== "metric-flow") {
      chosen = "metric-flow";
    } else {
      // Rotate through clean engineering whiteboard layouts so adjacent slides always feel fresh
      const middlePool: SceneArchetype[] = ["node-pipeline", "metric-flow", "comparison-vs", "hook-list"];
      const preferred = middlePool[(i - 1) % middlePool.length];
      chosen = preferred === prev ? middlePool[i % middlePool.length] : preferred;
    }

    result.push(chosen);
  }

  return result;
}
