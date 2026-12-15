import React from "react";
import {
  AbsoluteFill,
  Audio,
  Sequence,
  interpolate,
  spring,
  staticFile,
  useCurrentFrame,
  useVideoConfig,
} from "remotion";
import { AutoEpisodeProps } from "./AutoEpisodeVideo";
import { MONO_FONT, WB } from "./theme";
import { useVietnameseFont } from "./useVietnameseFont";

/**
 * Default / stub 9:16 vertical (1080x1920 @ 30fps) composition for TikTok & YouTube Shorts.
 * Respects TikTok UI safe zones (top 180px, bottom 340px, right 140px) and Clean Canvas.
 * Antigravity CLI (agy) Pass 2 overwrites this file when rendering bespoke 9:16 episodes.
 */
export const GeneratedEpisodeVertical: React.FC<AutoEpisodeProps> = (props) => {
  const frame = useCurrentFrame();
  const { fps, durationInFrames } = useVideoConfig();
  useVietnameseFont();

  const slides = props.slides && props.slides.length > 0 ? props.slides : [
    {
      heading: props.title || "Build Channel 9:16",
      bullets: ["1080x1920 @ 30fps", "TikTok & YouTube Shorts"],
      codeSnippet: null,
    },
  ];

  const totalSecs = Math.max(1, props.durationInSecs || durationInFrames / fps);
  const progressPct = Math.min(100, Math.max(0, (frame / Math.max(1, durationInFrames)) * 100));

  return (
    <AbsoluteFill
      style={{
        backgroundColor: WB.canvasBg,
        fontFamily: '"Be Vietnam Pro", "Segoe UI", sans-serif',
        overflow: "hidden",
      }}
    >
      {/* Subtle engineering blueprint grid */}
      <AbsoluteFill
        style={{
          backgroundImage: `linear-gradient(${WB.gridLine} 1px, transparent 1px), linear-gradient(90deg, ${WB.gridLine} 1px, transparent 1px)`,
          backgroundSize: "64px 64px",
        }}
      />

      {props.audioPath ? <Audio src={staticFile(props.audioPath)} /> : null}

      {slides.map((slide, idx) => {
        const defaultSlot = totalSecs / slides.length;
        const startSecs = slide.startSecs ?? idx * defaultSlot;
        const endSecs = slide.endSecs ?? (idx + 1) * defaultSlot;
        const fromFrame = Math.max(0, Math.round(startSecs * fps));
        const durFrames = Math.max(
          15,
          Math.round(Math.max(0.5, endSecs - startSecs) * fps),
        );

        return (
          <Sequence key={idx} from={fromFrame} durationInFrames={durFrames}>
            <VerticalSlideCard
              heading={slide.heading}
              bullets={slide.bullets || []}
              codeSnippet={slide.codeSnippet ?? null}
              slideIndex={idx}
            />
          </Sequence>
        );
      })}

      {/* Thin 3px bottom progress bar (Clean Canvas) */}
      <div
        style={{
          position: "absolute",
          left: 0,
          bottom: 0,
          width: `${progressPct}%`,
          height: 3,
          backgroundColor: WB.amber,
        }}
      />
    </AbsoluteFill>
  );
};

const VerticalSlideCard: React.FC<{
  heading: string;
  bullets: string[];
  codeSnippet: string | null;
  slideIndex: number;
}> = ({ heading, bullets, codeSnippet, slideIndex }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();

  const enter = spring({
    frame,
    fps,
    config: { damping: 16, stiffness: 120 },
  });
  const translateY = interpolate(enter, [0, 1], [36, 0]);
  const scale = interpolate(frame, [0, 180], [0.985, 1.015], {
    extrapolateRight: "clamp",
  });

  const accentColors = [WB.amber, WB.slateBlue, WB.sage, WB.terracotta, WB.coral];
  const accent = accentColors[slideIndex % accentColors.length];

  return (
    <AbsoluteFill
      style={{
        paddingTop: 210,
        paddingBottom: 360,
        paddingLeft: 64,
        paddingRight: 140,
        display: "flex",
        flexDirection: "column",
        justifyContent: "center",
        transform: `translateY(${translateY}px) scale(${scale})`,
        opacity: enter,
      }}
    >
      <div
        style={{
          width: 72,
          height: 6,
          borderRadius: 3,
          backgroundColor: accent,
          marginBottom: 28,
        }}
      />

      <div
        style={{
          color: WB.textPrimary,
          fontSize: 54,
          fontWeight: 800,
          lineHeight: 1.2,
          letterSpacing: "-0.02em",
          marginBottom: 40,
        }}
      >
        {heading}
      </div>

      <div style={{ display: "flex", flexDirection: "column", gap: 22 }}>
        {bullets.map((b, bIdx) => {
          const bEnter = spring({
            frame: Math.max(0, frame - (bIdx + 1) * 7),
            fps,
            config: { damping: 16, stiffness: 130 },
          });
          return (
            <div
              key={bIdx}
              style={{
                backgroundColor: WB.surface,
                border: `2px solid ${WB.border}`,
                borderLeft: `6px solid ${accent}`,
                borderRadius: 16,
                padding: "22px 28px",
                color: WB.textPrimary,
                fontSize: 32,
                fontWeight: 600,
                lineHeight: 1.35,
                opacity: bEnter,
                transform: `translateX(${interpolate(bEnter, [0, 1], [24, 0])}px)`,
              }}
            >
              {b}
            </div>
          );
        })}
      </div>

      {codeSnippet ? (
        <pre
          style={{
            marginTop: 32,
            backgroundColor: WB.terminalBg,
            border: `2px solid ${WB.border}`,
            borderRadius: 16,
            padding: "24px 28px",
            color: WB.slateBlue,
            fontFamily: MONO_FONT,
            fontSize: 24,
            lineHeight: 1.5,
            whiteSpace: "pre-wrap",
            overflow: "hidden",
          }}
        >
          {codeSnippet}
        </pre>
      ) : null}
    </AbsoluteFill>
  );
};
