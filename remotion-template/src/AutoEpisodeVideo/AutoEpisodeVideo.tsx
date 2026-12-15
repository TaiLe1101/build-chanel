import React from "react";
import {
  AbsoluteFill,
  Audio,
  Sequence,
  interpolate,
  staticFile,
  useCurrentFrame,
  useVideoConfig,
} from "remotion";
import { SfxCue, SfxTrack } from "../sfx/SfxTrack";
import {
  CodeTerminalScene,
  ComparisonVsScene,
  HookListScene,
  MetricFlowScene,
  NodePipelineScene,
  OutroSynthesisScene,
} from "./SceneArchetypes";
import { SceneArchetype, classifySlides } from "./sceneClassifier";
import { WB } from "./theme";
import { AutoEpisodeVideoProps, SlideItem } from "./types";
export type AutoEpisodeProps = AutoEpisodeVideoProps;
import { useVietnameseFont, vietnameseFontFamily } from "./useVietnameseFont";

const SlideSceneWrapper: React.FC<{
  slide: SlideItem;
  archetype: SceneArchetype;
  episodeIndex: number;
  slideIndex: number;
  totalSlides: number;
  durationInFrames: number;
}> = ({ slide, archetype, episodeIndex, slideIndex, totalSlides, durationInFrames }) => {
  const frame = useCurrentFrame();

  // Subtle continuous camera drift so no frame ever looks static/dead
  const cameraScale = interpolate(frame, [0, durationInFrames], [1, 1.016], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });
  const fadeOut = interpolate(
    frame,
    [Math.max(0, durationInFrames - 8), durationInFrames],
    [1, 0],
    {
      extrapolateLeft: "clamp",
      extrapolateRight: "clamp",
    }
  );

  const sceneProps = {
    slide,
    episodeIndex,
    slideIndex,
    totalSlides,
    durationInFrames,
  };

  let content: React.ReactNode;
  switch (archetype) {
    case "hook-list":
      content = <HookListScene {...sceneProps} />;
      break;
    case "comparison-vs":
      content = <ComparisonVsScene {...sceneProps} />;
      break;
    case "node-pipeline":
      content = <NodePipelineScene {...sceneProps} />;
      break;
    case "metric-flow":
      content = <MetricFlowScene {...sceneProps} />;
      break;
    case "code-terminal":
      content = <CodeTerminalScene {...sceneProps} />;
      break;
    case "outro-synthesis":
      content = <OutroSynthesisScene {...sceneProps} />;
      break;
  }

  return (
    <AbsoluteFill style={{ opacity: fadeOut }}>
      <div
        style={{
          position: "absolute",
          left: 104,
          right: 104,
          top: 72,
          bottom: 72,
          transform: `scale(${cameraScale})`,
          transformOrigin: "center center",
        }}
      >
        {content}
      </div>
    </AbsoluteFill>
  );
};

export const AutoEpisodeVideo: React.FC<AutoEpisodeVideoProps> = ({
  channelName,
  episodeIndex,
  title,
  audioPath,
  slides,
}) => {
  useVietnameseFont();
  const frame = useCurrentFrame();
  const { durationInFrames, fps } = useVideoConfig();

  const effectiveSlides: SlideItem[] =
    slides.length > 0
      ? slides
      : [
          {
            heading: title || `Episode #${episodeIndex}`,
            bullets: [channelName || "Auto YouTube Studio"],
            codeSnippet: null,
          },
        ];

  const archetypes = classifySlides(effectiveSlides);

  const hasMeasuredSlideTimings = effectiveSlides.every(
    (s) =>
      typeof s.startSecs === "number" &&
      typeof s.endSecs === "number" &&
      Number.isFinite(s.startSecs) &&
      Number.isFinite(s.endSecs) &&
      s.endSecs > s.startSecs
  );

  const slideWindows: Array<{ from: number; durationInFrames: number }> = hasMeasuredSlideTimings
    ? effectiveSlides.map((slide, idx) => {
        const from = Math.max(0, Math.round((slide.startSecs as number) * fps));
        const isLast = idx === effectiveSlides.length - 1;
        const rawEnd = Math.round((slide.endSecs as number) * fps);
        const nextFrom = isLast
          ? Math.max(durationInFrames, rawEnd)
          : Math.round((effectiveSlides[idx + 1].startSecs as number) * fps);
        const end = Math.max(from + 15, nextFrom);
        return { from, durationInFrames: end - from };
      })
    : (() => {
        const baseFrames = Math.max(30, Math.floor(durationInFrames / effectiveSlides.length));
        return effectiveSlides.map((_, idx) => {
          const from = idx * baseFrames;
          const dur =
            idx === effectiveSlides.length - 1
              ? Math.max(30, durationInFrames - baseFrames * (effectiveSlides.length - 1))
              : baseFrames;
          return { from, durationInFrames: dur };
        });
      })();

  // Synchronized SFX cues aligned to exact slide start frames
  const sfxCues: SfxCue[] = slideWindows.flatMap((win, idx) => {
    const start = win.from;
    const dur = win.durationInFrames;
    const archetype = archetypes[idx];
    const cues: SfxCue[] = [
      {
        frame: Math.max(0, start),
        sound: archetype === "outro-synthesis" ? "chime" : "mallet",
      },
    ];
    if (dur > 36) {
      cues.push({
        frame: start + 14,
        sound: archetype === "metric-flow" || archetype === "code-terminal" ? "ding" : "pop",
      });
    }
    if (dur > 75) {
      cues.push({ frame: start + 34, sound: "tick" });
    }
    return cues;
  });

  // Slow infinite-canvas blueprint grid drift
  const gridOffsetX = interpolate(frame, [0, Math.max(1, durationInFrames)], [0, -WB.gridSize * 2], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });
  const gridOffsetY = interpolate(frame, [0, Math.max(1, durationInFrames)], [0, -WB.gridSize], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });

  return (
    <AbsoluteFill
      style={{
        background: WB.canvasBg,
        color: WB.textPrimary,
        fontFamily: vietnameseFontFamily,
        whiteSpace: "pre-line",
      }}
    >
      {/* Architectural Blueprint Grid Overlay with subtle continuous drift */}
      <AbsoluteFill
        style={{
          backgroundImage: `linear-gradient(${WB.gridLine} 1px, transparent 1px), linear-gradient(90deg, ${WB.gridLine} 1px, transparent 1px)`,
          backgroundSize: `${WB.gridSize}px ${WB.gridSize}px`,
          backgroundPosition: `${gridOffsetX}px ${gridOffsetY}px`,
        }}
      />

      {/* Narration Audio */}
      {audioPath ? <Audio src={staticFile(audioPath)} /> : null}

      {/* Synthesized SFX Track */}
      <SfxTrack cues={sfxCues} />

      {/* Slides Sequence (frame-exact when startSecs/endSecs are provided) */}
      {effectiveSlides.map((slide, idx) => (
        <Sequence
          key={idx}
          from={slideWindows[idx].from}
          durationInFrames={slideWindows[idx].durationInFrames}
        >
          <SlideSceneWrapper
            slide={slide}
            archetype={archetypes[idx]}
            episodeIndex={episodeIndex}
            slideIndex={idx}
            totalSlides={effectiveSlides.length}
            durationInFrames={slideWindows[idx].durationInFrames}
          />
        </Sequence>
      ))}

      {/* Ultra-Thin 2px Bottom Progress Bar (Warm Amber -> Terracotta) */}
      <div
        style={{
          position: "absolute",
          left: 0,
          right: 0,
          bottom: 0,
          height: 2,
          background: "rgba(255, 255, 255, 0.06)",
          zIndex: 45,
        }}
      >
        <div
          style={{
            width: `${Math.min(100, (frame / Math.max(1, durationInFrames)) * 100)}%`,
            height: "100%",
            background: `linear-gradient(90deg, ${WB.amber} 0%, ${WB.terracotta} 100%)`,
          }}
        />
      </div>
    </AbsoluteFill>
  );
};
