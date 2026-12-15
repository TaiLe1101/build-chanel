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
import { SfxCue, SfxTrack } from "../sfx/SfxTrack";
import { AutoEpisodeProps } from "./AutoEpisodeVideo";
import { MONO_FONT, WB } from "./theme";
import { SubtitleCue } from "./types";
import { useVietnameseFont, vietnameseFontFamily } from "./useVietnameseFont";

/**
 * Measured slide timings from ep_01_metadata.json (fallback if props omit startSecs/endSecs).
 */
const FALLBACK_SLIDE_TIMINGS: Array<{ startSecs: number; endSecs: number }> = [
  { startSecs: 0.0, endSecs: 13.5417 },
  { startSecs: 13.5417, endSecs: 25.6927 },
  { startSecs: 25.6927, endSecs: 38.0119 },
  { startSecs: 38.0119, endSecs: 51.3064 },
  { startSecs: 51.3064, endSecs: 63.9765 },
  { startSecs: 63.9765, endSecs: 76.5999 },
  { startSecs: 76.5999, endSecs: 90.0641 },
  { startSecs: 90.0641, endSecs: 103.7702 },
  { startSecs: 103.7702, endSecs: 115.6066 },
  { startSecs: 115.6066, endSecs: 128.5418 },
  { startSecs: 128.5418, endSecs: 143.1148 },
  { startSecs: 143.1148, endSecs: 154.5134 },
];

/**
 * TikTok / YouTube Shorts 9:16 Safe Zone (1080x1920 @ 30fps):
 * Top >= 180px, Bottom >= 340px, Right >= 140px.
 */
const SAFE_ZONE: React.CSSProperties = {
  position: "absolute",
  top: 196,
  bottom: 356,
  left: 64,
  right: 148,
  display: "flex",
  flexDirection: "column",
  justifyContent: "center",
};

interface SceneContextProps {
  cueFrames: number[];
  durationInFrames: number;
}

/**
 * Extracts frame offsets relative to a slide's start from props.subtitles[].startSecs,
 * falling back to measured cue offsets when subtitles are absent.
 */
function resolveCueFrames(
  subtitles: SubtitleCue[] | undefined,
  slideStartSecs: number,
  slideEndSecs: number,
  fallbackOffsetsSecs: number[],
  fps: number,
): number[] {
  if (subtitles && subtitles.length > 0) {
    const matched = subtitles
      .filter(
        (sub) =>
          sub.startSecs >= slideStartSecs - 0.12 &&
          sub.startSecs < slideEndSecs - 0.15,
      )
      .map((sub) => Math.max(0, Math.round((sub.startSecs - slideStartSecs) * fps)));

    if (matched.length >= fallbackOffsetsSecs.length) {
      return matched;
    }
    if (matched.length > 0) {
      return fallbackOffsetsSecs.map((sec, idx) =>
        idx < matched.length ? matched[idx] : Math.max(0, Math.round(sec * fps)),
      );
    }
  }
  return fallbackOffsetsSecs.map((sec) => Math.max(0, Math.round(sec * fps)));
}

function useCueSpring(frame: number, fps: number, startFrame: number, damping = 15, stiffness = 135): number {
  return spring({
    frame: Math.max(0, frame - startFrame),
    fps,
    config: { damping, stiffness },
  });
}

function useDrawProgress(frame: number, startFrame: number, durationFrames: number): number {
  return interpolate(frame, [startFrame, startFrame + durationFrames], [0, 1], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });
}

/**
 * Subtle continuous camera drift + crisp scene exit fade.
 */
const SceneShell: React.FC<{
  durationInFrames: number;
  children: React.ReactNode;
}> = ({ durationInFrames, children }) => {
  const frame = useCurrentFrame();
  const cameraScale = interpolate(frame, [0, Math.max(1, durationInFrames)], [0.992, 1.016], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });
  const fadeOut = interpolate(
    frame,
    [Math.max(0, durationInFrames - 7), durationInFrames],
    [1, 0],
    { extrapolateLeft: "clamp", extrapolateRight: "clamp" },
  );

  return (
    <AbsoluteFill style={{ opacity: fadeOut }}>
      <div
        style={{
          ...SAFE_ZONE,
          transform: `scale(${cameraScale})`,
          transformOrigin: "center center",
        }}
      >
        {children}
      </div>
    </AbsoluteFill>
  );
};

const CategoryPill: React.FC<{
  label: string;
  accent: string;
  bg: string;
  progress: number;
}> = ({ label, accent, bg, progress }) => (
  <div
    style={{
      alignSelf: "flex-start",
      display: "inline-flex",
      alignItems: "center",
      gap: 12,
      padding: "10px 20px",
      borderRadius: 999,
      backgroundColor: bg,
      border: `2px solid ${accent}`,
      color: accent,
      fontSize: 22,
      fontWeight: 800,
      letterSpacing: "0.08em",
      textTransform: "uppercase",
      marginBottom: 20,
      opacity: progress,
      transform: `translateY(${interpolate(progress, [0, 1], [-18, 0])}px)`,
    }}
  >
    <span
      style={{
        width: 10,
        height: 10,
        borderRadius: "50%",
        backgroundColor: accent,
      }}
    />
    {label}
  </div>
);

const SceneHeading: React.FC<{
  text: string;
  progress: number;
  accent?: string;
}> = ({ text, progress, accent = WB.amber }) => (
  <div
    style={{
      marginBottom: 32,
      opacity: progress,
      transform: `translateY(${interpolate(progress, [0, 1], [24, 0])}px)`,
    }}
  >
    <div
      style={{
        fontSize: 52,
        fontWeight: 900,
        lineHeight: 1.15,
        letterSpacing: "-0.02em",
        color: WB.textPrimary,
      }}
    >
      {text}
    </div>
    <div
      style={{
        marginTop: 16,
        width: interpolate(progress, [0, 1], [0, 120]),
        height: 6,
        borderRadius: 3,
        backgroundColor: accent,
      }}
    />
  </div>
);

const VerticalConnectorArrow: React.FC<{
  progress: number;
  color?: string;
  height?: number;
  label?: string;
}> = ({ progress, color = WB.amber, height = 56, label }) => {
  const lineLen = Math.max(12, height - 14);
  const dashOffset = lineLen * (1 - progress);
  return (
    <div
      style={{
        display: "flex",
        alignItems: "center",
        justifyContent: "center",
        height,
        position: "relative",
        margin: "4px 0",
      }}
    >
      <svg width={44} height={height} viewBox={`0 0 44 ${height}`}>
        <line
          x1={22}
          y1={2}
          x2={22}
          y2={height - 12}
          stroke={color}
          strokeWidth={4}
          strokeLinecap="round"
          strokeDasharray={lineLen}
          strokeDashoffset={dashOffset}
        />
        <polygon
          points={`12,${height - 15} 32,${height - 15} 22,${height - 2}`}
          fill={color}
          opacity={progress > 0.7 ? interpolate(progress, [0.7, 1], [0, 1]) : 0}
        />
      </svg>
      {label ? (
        <span
          style={{
            position: "absolute",
            left: "calc(50% + 28px)",
            fontFamily: MONO_FONT,
            fontSize: 22,
            fontWeight: 700,
            color,
            opacity: progress,
          }}
        >
          {label}
        </span>
      ) : null}
    </div>
  );
};

/* ============================================================================
 * SCENE 0 (0.00s -> 13.54s): 70% Lỗ Hổng Từ Bộ Nhớ
 * ============================================================================ */
const Scene00MemoryHook: React.FC<SceneContextProps> = ({ cueFrames }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();

  const c0 = cueFrames[0] ?? 0;
  const c1 = cueFrames[1] ?? 131;
  const c2 = cueFrames[2] ?? 178;
  const c3 = cueFrames[3] ?? 315;

  const p0 = useCueSpring(frame, fps, c0);
  const crashFlash = useDrawProgress(frame, c0 + 55, 18);
  const p1 = useCueSpring(frame, fps, c1);
  const p2 = useCueSpring(frame, fps, c2);
  const pctVal = Math.round(
    interpolate(frame, [c2, c2 + 34], [0, 70], {
      extrapolateLeft: "clamp",
      extrapolateRight: "clamp",
    }),
  );
  const barFill = useDrawProgress(frame, c2 + 4, 34);
  const p3 = useCueSpring(frame, fps, c3);

  const isCrashed = frame >= c0 + 55;

  return (
    <div style={{ display: "flex", flexDirection: "column" }}>
      <CategoryPill
        label="TẬP 01 • MEMORY SAFETY"
        accent={WB.coral}
        bg={WB.coralSoft}
        progress={p0}
      />
      <SceneHeading text="70% Lỗ Hổng Từ Bộ Nhớ" progress={p0} accent={WB.coral} />

      {/* Peak-hour server status card */}
      <div
        style={{
          backgroundColor: WB.surface,
          border: `2px solid ${isCrashed ? WB.coral : WB.border}`,
          borderRadius: 20,
          padding: "24px 28px",
          marginBottom: 24,
          opacity: p0,
          transform: `translateY(${interpolate(p0, [0, 1], [28, 0])}px)`,
        }}
      >
        <div
          style={{
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
            marginBottom: 16,
          }}
        >
          <span
            style={{
              fontFamily: MONO_FONT,
              fontSize: 24,
              fontWeight: 700,
              color: WB.textSecondary,
            }}
          >
            PROD-CLUSTER • GIỜ CAO ĐIỂM
          </span>
          <span
            style={{
              padding: "6px 14px",
              borderRadius: 8,
              backgroundColor: isCrashed ? WB.coralSoft : WB.sageSoft,
              color: isCrashed ? WB.coral : WB.sage,
              fontFamily: MONO_FONT,
              fontSize: 22,
              fontWeight: 800,
            }}
          >
            {isCrashed ? "503 CRASH" : "99.9% OK"}
          </span>
        </div>

        {/* Heartbeat -> Crash SVG */}
        <svg width="100%" height={84} viewBox="0 0 800 84">
          <path
            d="M 0 46 L 140 46 L 165 20 L 190 66 L 215 46 L 360 46 L 385 18 L 410 68 L 435 46 L 520 46 L 545 8 L 570 76 L 595 76 L 800 76"
            fill="none"
            stroke={isCrashed ? WB.coral : WB.sage}
            strokeWidth={5}
            strokeLinecap="round"
            strokeLinejoin="round"
            strokeDasharray={980}
            strokeDashoffset={980 * (1 - useDrawProgress(frame, c0 + 8, 60))}
          />
          {crashFlash > 0 ? (
            <circle cx={568} cy={76} r={10 + crashFlash * 8} fill={WB.coral} opacity={0.35} />
          ) : null}
        </svg>
      </div>

      {/* Source badges: Microsoft + Google Chrome */}
      <div
        style={{
          display: "flex",
          gap: 18,
          marginBottom: 24,
          opacity: p1,
          transform: `translateY(${interpolate(p1, [0, 1], [20, 0])}px)`,
        }}
      >
        {["Microsoft Security", "Google Chrome"].map((src) => (
          <div
            key={src}
            style={{
              flex: 1,
              backgroundColor: WB.surfaceElevated,
              border: `2px solid ${WB.border}`,
              borderRadius: 16,
              padding: "18px 22px",
              fontSize: 26,
              fontWeight: 700,
              color: WB.textPrimary,
              textAlign: "center",
            }}
          >
            {src}
          </div>
        ))}
      </div>

      {/* Big 70% Stat Card */}
      <div
        style={{
          backgroundColor: WB.surface,
          border: `2px solid ${WB.coral}`,
          borderRadius: 24,
          padding: "30px 32px",
          marginBottom: 24,
          opacity: p2,
          transform: `scale(${interpolate(p2, [0, 1], [0.92, 1])})`,
        }}
      >
        <div style={{ display: "flex", alignItems: "baseline", gap: 20 }}>
          <span
            style={{
              fontFamily: MONO_FONT,
              fontSize: 112,
              fontWeight: 900,
              lineHeight: 1,
              color: WB.coral,
            }}
          >
            {pctVal}%
          </span>
          <div style={{ fontSize: 30, fontWeight: 700, color: WB.textPrimary, lineHeight: 1.3 }}>
            Lỗ hổng bảo mật nghiêm trọng
            <div style={{ fontSize: 25, color: WB.textMuted, fontWeight: 600, marginTop: 6 }}>
              bắt nguồn từ lỗi quản lý bộ nhớ
            </div>
          </div>
        </div>

        {/* 70/30 visual bar */}
        <div
          style={{
            marginTop: 24,
            height: 22,
            borderRadius: 11,
            backgroundColor: WB.terminalBg,
            overflow: "hidden",
            display: "flex",
          }}
        >
          <div
            style={{
              width: `${70 * barFill}%`,
              height: "100%",
              backgroundColor: WB.coral,
              borderRadius: 11,
            }}
          />
        </div>
      </div>

      {/* Closing hook question */}
      <div
        style={{
          backgroundColor: WB.amberSoft,
          border: `2px solid ${WB.amber}`,
          borderRadius: 18,
          padding: "22px 28px",
          fontSize: 30,
          fontWeight: 800,
          color: WB.amber,
          textAlign: "center",
          opacity: p3,
          transform: `translateY(${interpolate(p3, [0, 1], [22, 0])}px)`,
        }}
      >
        Tại sao lỗi này lặp lại suốt nhiều thập kỷ?
      </div>
    </div>
  );
};

/* ============================================================================
 * SCENE 1 (13.54s -> 25.69s): Nghịch Lý Chọn Một Trong Hai
 * ============================================================================ */
const Scene01Paradox: React.FC<SceneContextProps> = ({ cueFrames }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();

  const p0 = useCueSpring(frame, fps, cueFrames[0] ?? 0);
  const p1 = useCueSpring(frame, fps, cueFrames[1] ?? 78);
  const p2 = useCueSpring(frame, fps, cueFrames[2] ?? 185);
  const p3 = useCueSpring(frame, fps, cueFrames[3] ?? 296);

  return (
    <div style={{ display: "flex", flexDirection: "column" }}>
      <CategoryPill
        label="NGHỊCH LÝ 50 NĂM"
        accent={WB.amber}
        bg={WB.amberSoft}
        progress={p0}
      />
      <SceneHeading text="Nghịch Lý Chọn Một Trong Hai" progress={p0} accent={WB.amber} />

      {/* Top Choice: Speed */}
      <div
        style={{
          backgroundColor: WB.surface,
          border: `2px solid ${WB.amber}`,
          borderLeft: `8px solid ${WB.amber}`,
          borderRadius: 22,
          padding: "28px 30px",
          opacity: p1,
          transform: `translateX(${interpolate(p1, [0, 1], [-36, 0])}px)`,
        }}
      >
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
          <div style={{ fontSize: 36, fontWeight: 900, color: WB.amber }}>TỐC ĐỘ TỐI ĐA</div>
          <span
            style={{
              fontFamily: MONO_FONT,
              fontSize: 26,
              fontWeight: 800,
              color: WB.canvasBg,
              backgroundColor: WB.amber,
              padding: "6px 16px",
              borderRadius: 10,
            }}
          >
            C / C++
          </span>
        </div>
        <div style={{ fontSize: 28, color: WB.textSecondary, marginTop: 14, lineHeight: 1.4 }}>
          Chạy sát phần cứng, không độ trễ trung gian
        </div>
        <div
          style={{
            marginTop: 16,
            display: "inline-block",
            padding: "8px 16px",
            borderRadius: 10,
            backgroundColor: WB.coralSoft,
            color: WB.coral,
            fontSize: 24,
            fontWeight: 700,
          }}
        >
          Đánh đổi: Rủi ro lỗi bộ nhớ cực cao
        </div>
      </div>

      {/* VS Divider */}
      <div
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "center",
          gap: 18,
          margin: "22px 0",
          opacity: p2,
          transform: `scale(${interpolate(p2, [0, 1], [0.7, 1])})`,
        }}
      >
        <div style={{ flex: 1, height: 2, backgroundColor: WB.border }} />
        <div
          style={{
            width: 68,
            height: 68,
            borderRadius: 34,
            backgroundColor: WB.surfaceElevated,
            border: `2px solid ${WB.amber}`,
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
            fontFamily: MONO_FONT,
            fontSize: 28,
            fontWeight: 900,
            color: WB.amber,
          }}
        >
          VS
        </div>
        <div style={{ flex: 1, height: 2, backgroundColor: WB.border }} />
      </div>

      {/* Bottom Choice: Safety */}
      <div
        style={{
          backgroundColor: WB.surface,
          border: `2px solid ${WB.slateBlue}`,
          borderLeft: `8px solid ${WB.slateBlue}`,
          borderRadius: 22,
          padding: "28px 30px",
          opacity: p2,
          transform: `translateX(${interpolate(p2, [0, 1], [36, 0])}px)`,
        }}
      >
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
          <div style={{ fontSize: 36, fontWeight: 900, color: WB.slateBlue }}>AN TOÀN TỰ ĐỘNG</div>
          <span
            style={{
              fontFamily: MONO_FONT,
              fontSize: 26,
              fontWeight: 800,
              color: WB.canvasBg,
              backgroundColor: WB.slateBlue,
              padding: "6px 16px",
              borderRadius: 10,
            }}
          >
            Java / Go
          </span>
        </div>
        <div style={{ fontSize: 28, color: WB.textSecondary, marginTop: 14, lineHeight: 1.4 }}>
          Tự động dọn RAM, hạn chế sập hệ thống
        </div>
        <div
          style={{
            marginTop: 16,
            display: "inline-block",
            padding: "8px 16px",
            borderRadius: 10,
            backgroundColor: WB.terracottaSoft,
            color: WB.terracotta,
            fontSize: 24,
            fontWeight: 700,
          }}
        >
          Đánh đổi: Hy sinh tốc độ & độ trễ
        </div>
      </div>

      {/* Bottom conclusion pill */}
      <div
        style={{
          marginTop: 30,
          backgroundColor: WB.surfaceElevated,
          border: `2px solid ${WB.border}`,
          borderRadius: 18,
          padding: "22px 28px",
          textAlign: "center",
          fontSize: 30,
          fontWeight: 800,
          color: WB.textPrimary,
          opacity: p3,
          transform: `translateY(${interpolate(p3, [0, 1], [24, 0])}px)`,
        }}
      >
        Luôn phải chọn <span style={{ color: WB.amber }}>1 trong 2</span> suốt 50 năm
      </div>
    </div>
  );
};

/* ============================================================================
 * SCENE 2 (25.69s -> 38.01s): Quản Lý Bộ Nhớ Thủ Công
 * ============================================================================ */
const Scene02ManualMemory: React.FC<SceneContextProps> = ({ cueFrames }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();

  const c0 = cueFrames[0] ?? 0;
  const c1 = cueFrames[1] ?? 119;
  const c2 = cueFrames[2] ?? 220;
  const c3 = cueFrames[3] ?? 291;

  const p0 = useCueSpring(frame, fps, c0);
  const p1 = useCueSpring(frame, fps, c1);
  const arrow1 = useDrawProgress(frame, c1 + 12, 20);
  const p1b = useCueSpring(frame, fps, c1 + 26);
  const arrow2 = useDrawProgress(frame, c1 + 42, 20);
  const p2 = useCueSpring(frame, fps, c2);
  const p3 = useCueSpring(frame, fps, c3);

  const dangerActive = frame >= c3;

  return (
    <div style={{ display: "flex", flexDirection: "column" }}>
      <CategoryPill
        label="CÁCH MẶC ĐỊNH #1 • C / C++"
        accent={WB.terracotta}
        bg={WB.terracottaSoft}
        progress={p0}
      />
      <SceneHeading text="Quản Lý Bộ Nhớ Thủ Công" progress={p0} accent={WB.terracotta} />

      {/* Vertical Flow: Top -> Bottom */}
      <div
        style={{
          backgroundColor: WB.surface,
          border: `2px solid ${WB.amber}`,
          borderRadius: 20,
          padding: "24px 28px",
          opacity: p1,
          transform: `translateY(${interpolate(p1, [0, 1], [24, 0])}px)`,
        }}
      >
        <div style={{ fontFamily: MONO_FONT, fontSize: 30, fontWeight: 800, color: WB.amber }}>
          1. malloc() / new
        </div>
        <div style={{ fontSize: 27, color: WB.textSecondary, marginTop: 8 }}>
          Thuê phòng trọ — tự nhận chìa khóa RAM
        </div>
      </div>

      <VerticalConnectorArrow progress={arrow1} color={WB.amber} label="tự giữ chìa khóa" />

      <div
        style={{
          backgroundColor: WB.surface,
          border: `2px solid ${WB.sage}`,
          borderRadius: 20,
          padding: "24px 28px",
          opacity: p1b,
          transform: `translateY(${interpolate(p1b, [0, 1], [24, 0])}px)`,
        }}
      >
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
          <div style={{ fontFamily: MONO_FONT, fontSize: 30, fontWeight: 800, color: WB.sage }}>
            2. Chạy Trực Tiếp RAM
          </div>
          <span
            style={{
              padding: "6px 14px",
              borderRadius: 8,
              backgroundColor: WB.sageSoft,
              color: WB.sage,
              fontSize: 22,
              fontWeight: 800,
              opacity: p2,
            }}
          >
            SÁT PHẦN CỨNG
          </span>
        </div>
        <div style={{ fontSize: 27, color: WB.textSecondary, marginTop: 8 }}>
          Không qua trung gian → tốc độ cực nhanh
        </div>
      </div>

      <VerticalConnectorArrow
        progress={arrow2}
        color={dangerActive ? WB.coral : WB.slateBlue}
        label={dangerActive ? "QUÊN TRẢ PHÒNG!" : "tự nhớ ngày trả"}
      />

      <div
        style={{
          backgroundColor: dangerActive ? WB.coralSoft : WB.surface,
          border: `2px solid ${dangerActive ? WB.coral : WB.border}`,
          borderRadius: 20,
          padding: "24px 28px",
          opacity: p2,
          transform: `scale(${dangerActive ? interpolate(p3, [0, 1], [0.96, 1.02]) : 1})`,
        }}
      >
        <div
          style={{
            fontFamily: MONO_FONT,
            fontSize: 30,
            fontWeight: 800,
            color: dangerActive ? WB.coral : WB.slateBlue,
          }}
        >
          3. free() / delete
        </div>
        <div style={{ fontSize: 27, color: WB.textPrimary, marginTop: 8, fontWeight: 600 }}>
          {dangerActive
            ? "Sơ sẩy một dòng → Rò rỉ RAM & sập hệ thống!"
            : "Tự giải phóng bộ nhớ khi dùng xong"}
        </div>
      </div>
    </div>
  );
};

/* ============================================================================
 * SCENE 3 (38.01s -> 51.31s): Cơ Chế Garbage Collector
 * ============================================================================ */
const Scene03GarbageCollector: React.FC<SceneContextProps> = ({ cueFrames }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();

  const c0 = cueFrames[0] ?? 0;
  const c1 = cueFrames[1] ?? 64;
  const c2 = cueFrames[2] ?? 199;
  const c3 = cueFrames[3] ?? 298;

  const p0 = useCueSpring(frame, fps, c0);
  const p1 = useCueSpring(frame, fps, c1);
  const arrow1 = useDrawProgress(frame, c1 + 16, 22);
  const p2 = useCueSpring(frame, fps, c2);
  const sweepPos = useDrawProgress(frame, c2 + 12, 54);
  const p3 = useCueSpring(frame, fps, c3);

  const blocks = [
    { label: "Obj A", garbage: false },
    { label: "Rác #1", garbage: true },
    { label: "Obj B", garbage: false },
    { label: "Rác #2", garbage: true },
    { label: "Rác #3", garbage: true },
    { label: "Obj C", garbage: false },
  ];

  return (
    <div style={{ display: "flex", flexDirection: "column" }}>
      <CategoryPill
        label="CÁCH MẶC ĐỊNH #2 • RUNTIME GC"
        accent={WB.slateBlue}
        bg={WB.slateBlueSoft}
        progress={p0}
      />
      <SceneHeading text="Cơ Chế Garbage Collector" progress={p0} accent={WB.slateBlue} />

      {/* Languages row */}
      <div
        style={{
          display: "flex",
          gap: 16,
          opacity: p1,
          transform: `translateY(${interpolate(p1, [0, 1], [20, 0])}px)`,
        }}
      >
        {["Java", "Go", "JavaScript"].map((lang) => (
          <div
            key={lang}
            style={{
              flex: 1,
              backgroundColor: WB.surface,
              border: `2px solid ${WB.slateBlue}`,
              borderRadius: 16,
              padding: "18px 16px",
              textAlign: "center",
              fontFamily: MONO_FONT,
              fontSize: 28,
              fontWeight: 800,
              color: WB.slateBlue,
            }}
          >
            {lang}
          </div>
        ))}
      </div>

      <VerticalConnectorArrow progress={arrow1} color={WB.slateBlue} label="tự động dọn rác" />

      {/* Heap Scanner Visual */}
      <div
        style={{
          backgroundColor: WB.surface,
          border: `2px solid ${WB.border}`,
          borderRadius: 22,
          padding: "26px 28px",
          position: "relative",
          overflow: "hidden",
          opacity: p2,
          transform: `translateY(${interpolate(p2, [0, 1], [24, 0])}px)`,
        }}
      >
        <div
          style={{
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
            marginBottom: 20,
          }}
        >
          <span style={{ fontSize: 28, fontWeight: 800, color: WB.textPrimary }}>
            Đội Dọn Phòng Tự Động (GC)
          </span>
          <span
            style={{
              fontFamily: MONO_FONT,
              fontSize: 22,
              fontWeight: 700,
              color: WB.amber,
            }}
          >
            SCANNING HEAP
          </span>
        </div>

        <div
          style={{
            display: "grid",
            gridTemplateColumns: "1fr 1fr 1fr",
            gap: 14,
            position: "relative",
          }}
        >
          {blocks.map((blk, i) => {
            const colThreshold = ((i % 3) + 0.5) / 3;
            const swept = blk.garbage && sweepPos > colThreshold;
            return (
              <div
                key={blk.label}
                style={{
                  backgroundColor: swept
                    ? WB.terminalBg
                    : blk.garbage
                      ? WB.amberSoft
                      : WB.slateBlueSoft,
                  border: `2px solid ${
                    swept ? WB.borderSubtle : blk.garbage ? WB.amber : WB.slateBlue
                  }`,
                  borderRadius: 14,
                  padding: "22px 12px",
                  textAlign: "center",
                  fontFamily: MONO_FONT,
                  fontSize: 24,
                  fontWeight: 700,
                  color: swept ? WB.textMuted : blk.garbage ? WB.amber : WB.textPrimary,
                  opacity: swept ? 0.45 : 1,
                }}
              >
                {swept ? "FREED" : blk.label}
              </div>
            );
          })}
        </div>

        {/* Scanner bar */}
        {sweepPos > 0 && sweepPos < 1 ? (
          <div
            style={{
              position: "absolute",
              top: 74,
              bottom: 20,
              left: `${sweepPos * 92 + 4}%`,
              width: 5,
              backgroundColor: WB.amber,
              boxShadow: `0 0 18px ${WB.amber}`,
            }}
          />
        ) : null}
      </div>

      {/* Trade-off cards */}
      <div
        style={{
          marginTop: 26,
          display: "flex",
          flexDirection: "column",
          gap: 16,
          opacity: p3,
          transform: `translateY(${interpolate(p3, [0, 1], [24, 0])}px)`,
        }}
      >
        <div
          style={{
            backgroundColor: WB.sageSoft,
            border: `2px solid ${WB.sage}`,
            borderRadius: 16,
            padding: "20px 24px",
            fontSize: 28,
            fontWeight: 700,
            color: WB.sage,
          }}
        >
          ✓ Viết code nhàn hơn hẳn, ít rò rỉ bộ nhớ
        </div>
        <div
          style={{
            backgroundColor: WB.coralSoft,
            border: `2px solid ${WB.coral}`,
            borderRadius: 16,
            padding: "20px 24px",
            fontSize: 28,
            fontWeight: 700,
            color: WB.coral,
          }}
        >
          ✗ Cái giá phải trả: Độ trễ tăng đột ngột
        </div>
      </div>
    </div>
  );
};

/* ============================================================================
 * SCENE 4 (51.31s -> 63.98s): Thủ Công VS Garbage Collector
 * ============================================================================ */
const Scene04CracksVs: React.FC<SceneContextProps> = ({ cueFrames }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();

  const c0 = cueFrames[0] ?? 0;
  const c1 = cueFrames[1] ?? 96;
  const c2 = cueFrames[2] ?? 227;
  const c3 = cueFrames[3] ?? 322;

  const p0 = useCueSpring(frame, fps, c0);
  const p1 = useCueSpring(frame, fps, c1);
  const p2 = useCueSpring(frame, fps, c2);
  const spikeDraw = useDrawProgress(frame, c3 - 10, 32);

  return (
    <div style={{ display: "flex", flexDirection: "column" }}>
      <CategoryPill
        label="VẾT NỨT KHI SCALE HỆ THỐNG"
        accent={WB.coral}
        bg={WB.coralSoft}
        progress={p0}
      />
      <SceneHeading text="Thủ Công VS Garbage Collector" progress={p0} accent={WB.coral} />

      {/* Top Panel: Manual Memory Cracks */}
      <div
        style={{
          backgroundColor: WB.surface,
          border: `2px solid ${WB.coral}`,
          borderRadius: 22,
          padding: "26px 28px",
          marginBottom: 24,
          opacity: p1,
          transform: `translateY(${interpolate(p1, [0, 1], [28, 0])}px)`,
        }}
      >
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 18 }}>
          <span style={{ fontSize: 32, fontWeight: 900, color: WB.coral }}>QUẢN LÝ TAY (C/C++)</span>
          <span
            style={{
              padding: "6px 14px",
              borderRadius: 8,
              backgroundColor: WB.coralSoft,
              color: WB.coral,
              fontFamily: MONO_FONT,
              fontSize: 22,
              fontWeight: 800,
            }}
          >
            SẬP SERVER
          </span>
        </div>
        <div style={{ display: "flex", gap: 14, flexWrap: "wrap" }}>
          {["Use-after-free", "Buffer Overflow"].map((bug) => (
            <div
              key={bug}
              style={{
                flex: 1,
                minWidth: 260,
                backgroundColor: WB.terminalBg,
                border: `2px solid ${WB.coral}`,
                borderRadius: 14,
                padding: "16px 20px",
                fontFamily: MONO_FONT,
                fontSize: 26,
                fontWeight: 700,
                color: WB.textPrimary,
                textAlign: "center",
              }}
            >
              {bug}
            </div>
          ))}
        </div>
      </div>

      {/* Bottom Panel: GC Pause & Latency Spike */}
      <div
        style={{
          backgroundColor: WB.surface,
          border: `2px solid ${WB.amber}`,
          borderRadius: 22,
          padding: "26px 28px",
          opacity: p2,
          transform: `translateY(${interpolate(p2, [0, 1], [28, 0])}px)`,
        }}
      >
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 14 }}>
          <span style={{ fontSize: 32, fontWeight: 900, color: WB.amber }}>GARBAGE COLLECTOR</span>
          <span
            style={{
              padding: "6px 14px",
              borderRadius: 8,
              backgroundColor: WB.amberSoft,
              color: WB.amber,
              fontFamily: MONO_FONT,
              fontSize: 22,
              fontWeight: 800,
            }}
          >
            GC PAUSE
          </span>
        </div>

        <div style={{ fontSize: 26, color: WB.textSecondary, marginBottom: 18 }}>
          Dừng toàn bộ chương trình để dọn → giật lag độ trễ
        </div>

        {/* Latency Spike Graph */}
        <div
          style={{
            backgroundColor: WB.terminalBg,
            borderRadius: 16,
            padding: "18px 20px",
            border: `1px solid ${WB.border}`,
          }}
        >
          <div
            style={{
              display: "flex",
              justifyContent: "space-between",
              fontFamily: MONO_FONT,
              fontSize: 20,
              color: WB.textMuted,
              marginBottom: 8,
            }}
          >
            <span>P99 LATENCY (ms)</span>
            <span style={{ color: WB.coral, fontWeight: 800 }}>
              {spikeDraw > 0.5 ? "SPIKE +420ms!" : "12ms"}
            </span>
          </div>
          <svg width="100%" height={120} viewBox="0 0 760 120">
            <line x1={0} y1={100} x2={760} y2={100} stroke={WB.border} strokeWidth={2} />
            <path
              d="M 0 92 L 160 90 L 210 92 L 245 14 L 280 92 L 450 90 L 490 8 L 530 92 L 660 90 L 760 92"
              fill="none"
              stroke={WB.amber}
              strokeWidth={5}
              strokeLinecap="round"
              strokeLinejoin="round"
              strokeDasharray={1050}
              strokeDashoffset={1050 * (1 - spikeDraw)}
            />
          </svg>
        </div>
      </div>
    </div>
  );
};

/* ============================================================================
 * SCENE 5 (63.98s -> 76.60s): Kiểm Tra Tại Compile-Time
 * ============================================================================ */
const Scene05CompileTime: React.FC<SceneContextProps> = ({ cueFrames }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();

  const c0 = cueFrames[0] ?? 0;
  const c1 = cueFrames[1] ?? 70;
  const c2 = cueFrames[2] ?? 118;
  const c3 = cueFrames[3] ?? 210;
  const c4 = cueFrames[4] ?? 289;

  const p0 = useCueSpring(frame, fps, c0);
  const p1 = useCueSpring(frame, fps, c1);
  const p2 = useCueSpring(frame, fps, c2);
  const arrow = useDrawProgress(frame, c2 + 12, 24);
  const p3 = useCueSpring(frame, fps, c3);
  const p4 = useCueSpring(frame, fps, c4);

  return (
    <div style={{ display: "flex", flexDirection: "column" }}>
      <CategoryPill
        label="LẬT NGƯỢC TƯ DUY • RUST"
        accent={WB.amber}
        bg={WB.amberSoft}
        progress={p0}
      />
      <SceneHeading text="Kiểm Tra Tại Compile-Time" progress={p0} accent={WB.amber} />

      {/* Stage 1: Compile-time */}
      <div
        style={{
          backgroundColor: WB.surface,
          border: `3px solid ${WB.amber}`,
          borderRadius: 22,
          padding: "26px 28px",
          opacity: p1,
          transform: `translateY(${interpolate(p1, [0, 1], [24, 0])}px)`,
        }}
      >
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
          <span style={{ fontFamily: MONO_FONT, fontSize: 28, fontWeight: 900, color: WB.amber }}>
            1. COMPILE-TIME
          </span>
          <span
            style={{
              padding: "6px 14px",
              borderRadius: 8,
              backgroundColor: WB.amberSoft,
              color: WB.amber,
              fontSize: 22,
              fontWeight: 800,
              opacity: p2,
            }}
          >
            SOI BẢN VẼ
          </span>
        </div>
        <div style={{ fontSize: 28, color: WB.textPrimary, marginTop: 12, fontWeight: 600 }}>
          Kiểm tra 100% an toàn bộ nhớ ngay lúc biên dịch
        </div>
        <div
          style={{
            marginTop: 14,
            fontSize: 24,
            color: WB.textSecondary,
            opacity: p3,
          }}
        >
          Như kỹ sư giám sát duyệt kỹ bản vẽ trước khi xây nhà
        </div>
      </div>

      <VerticalConnectorArrow progress={arrow} color={WB.sage} label="0 chi phí runtime" />

      {/* Stage 2: Runtime */}
      <div
        style={{
          backgroundColor: WB.surface,
          border: `3px solid ${WB.sage}`,
          borderRadius: 22,
          padding: "26px 28px",
          opacity: p2,
          transform: `translateY(${interpolate(p2, [0, 1], [24, 0])}px)`,
        }}
      >
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
          <span style={{ fontFamily: MONO_FONT, fontSize: 28, fontWeight: 900, color: WB.sage }}>
            2. RUNTIME
          </span>
          <span
            style={{
              padding: "6px 14px",
              borderRadius: 8,
              backgroundColor: WB.sageSoft,
              color: WB.sage,
              fontSize: 22,
              fontWeight: 800,
            }}
          >
            NO GC
          </span>
        </div>
        <div style={{ fontSize: 28, color: WB.textPrimary, marginTop: 12, fontWeight: 600 }}>
          Không cần Garbage Collector — Tốc độ ngang C/C++
        </div>
      </div>

      {/* Zero-cost Abstraction Banner */}
      <div
        style={{
          marginTop: 28,
          backgroundColor: WB.sageSoft,
          border: `2px solid ${WB.sage}`,
          borderRadius: 18,
          padding: "22px 28px",
          textAlign: "center",
          fontFamily: MONO_FONT,
          fontSize: 32,
          fontWeight: 900,
          color: WB.sage,
          letterSpacing: "0.03em",
          opacity: p4,
          transform: `scale(${interpolate(p4, [0, 1], [0.92, 1])})`,
        }}
      >
        ZERO-COST ABSTRACTION
      </div>
    </div>
  );
};

/* ============================================================================
 * SCENE 6 (76.60s -> 90.06s): Quy Tắc Sở Hữu Ownership
 * ============================================================================ */
const Scene06Ownership: React.FC<SceneContextProps> = ({ cueFrames }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();

  const c0 = cueFrames[0] ?? 0;
  const c1 = cueFrames[1] ?? 137;
  const c2 = cueFrames[2] ?? 222;
  const c3 = cueFrames[3] ?? 296;

  const p0 = useCueSpring(frame, fps, c0);
  const p1 = useCueSpring(frame, fps, c1);
  const p2 = useCueSpring(frame, fps, c2);
  const arrowMove = useDrawProgress(frame, c2 + 8, 22);
  const p3 = useCueSpring(frame, fps, c3);

  return (
    <div style={{ display: "flex", flexDirection: "column" }}>
      <CategoryPill
        label="CHÌA KHÓA CỐT LÕI"
        accent={WB.amber}
        bg={WB.amberSoft}
        progress={p0}
      />
      <SceneHeading text="Quy Tắc Sở Hữu Ownership" progress={p0} accent={WB.amber} />

      {/* Rule 1: One Key */}
      <div
        style={{
          backgroundColor: WB.surface,
          border: `2px solid ${WB.amber}`,
          borderRadius: 20,
          padding: "24px 28px",
          display: "flex",
          alignItems: "center",
          gap: 22,
          marginBottom: 20,
          opacity: p1,
          transform: `translateY(${interpolate(p1, [0, 1], [24, 0])}px)`,
        }}
      >
        <div
          style={{
            width: 68,
            height: 68,
            borderRadius: 18,
            backgroundColor: WB.amberSoft,
            border: `2px solid ${WB.amber}`,
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
            flexShrink: 0,
          }}
        >
          <svg width={38} height={38} viewBox="0 0 24 24" fill="none">
            <circle cx={8} cy={12} r={4.5} stroke={WB.amber} strokeWidth={2.5} />
            <path d="M12.5 12H21M18 12V15.5M21 12V15" stroke={WB.amber} strokeWidth={2.5} strokeLinecap="round" />
          </svg>
        </div>
        <div>
          <div style={{ fontSize: 30, fontWeight: 800, color: WB.textPrimary }}>
            Cả nhà chỉ có 1 chiếc chìa khóa
          </div>
          <div style={{ fontSize: 24, color: WB.textSecondary, marginTop: 4 }}>
            Mỗi giá trị trong RAM có đúng 1 chủ sở hữu
          </div>
        </div>
      </div>

      {/* Rule 2: Transfer */}
      <div
        style={{
          backgroundColor: WB.surface,
          border: `2px solid ${WB.slateBlue}`,
          borderRadius: 20,
          padding: "24px 28px",
          marginBottom: 20,
          opacity: p2,
          transform: `translateY(${interpolate(p2, [0, 1], [24, 0])}px)`,
        }}
      >
        <div style={{ fontSize: 28, fontWeight: 800, color: WB.slateBlue, marginBottom: 18 }}>
          Tại mỗi thời điểm, chỉ 1 người giữ nó
        </div>

        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 16 }}>
          <div
            style={{
              flex: 1,
              padding: "16px 18px",
              borderRadius: 14,
              backgroundColor: WB.terminalBg,
              border: `2px solid ${arrowMove > 0.6 ? WB.borderSubtle : WB.amber}`,
              textAlign: "center",
              fontFamily: MONO_FONT,
              fontSize: 26,
              fontWeight: 800,
              color: arrowMove > 0.6 ? WB.textMuted : WB.amber,
              textDecoration: arrowMove > 0.6 ? "line-through" : "none",
            }}
          >
            Owner A
          </div>

          <svg width={100} height={36} viewBox="0 0 100 36">
            <line
              x1={6}
              y1={18}
              x2={80}
              y2={18}
              stroke={WB.amber}
              strokeWidth={4}
              strokeDasharray={74}
              strokeDashoffset={74 * (1 - arrowMove)}
            />
            <polygon
              points="76,8 94,18 76,28"
              fill={WB.amber}
              opacity={arrowMove > 0.7 ? 1 : 0}
            />
          </svg>

          <div
            style={{
              flex: 1,
              padding: "16px 18px",
              borderRadius: 14,
              backgroundColor: arrowMove > 0.6 ? WB.sageSoft : WB.terminalBg,
              border: `2px solid ${arrowMove > 0.6 ? WB.sage : WB.border}`,
              textAlign: "center",
              fontFamily: MONO_FONT,
              fontSize: 26,
              fontWeight: 800,
              color: arrowMove > 0.6 ? WB.sage : WB.textMuted,
            }}
          >
            Owner B
          </div>
        </div>
      </div>

      {/* Rule 3: Auto drop */}
      <div
        style={{
          backgroundColor: WB.sageSoft,
          border: `2px solid ${WB.sage}`,
          borderRadius: 20,
          padding: "24px 28px",
          opacity: p3,
          transform: `translateY(${interpolate(p3, [0, 1], [24, 0])}px)`,
        }}
      >
        <div style={{ fontFamily: MONO_FONT, fontSize: 28, fontWeight: 900, color: WB.sage }}>
          HẾT SCOPE → TỰ ĐỘNG DROP()
        </div>
        <div style={{ fontSize: 26, color: WB.textPrimary, marginTop: 8, fontWeight: 600 }}>
          Rời khỏi phòng → bộ nhớ tự thu hồi gọn gàng, không cần ai dọn
        </div>
      </div>
    </div>
  );
};

/* ============================================================================
 * SCENE 7 (90.06s -> 103.77s): 5 Dòng Code Chặn Bug Sớm
 * ============================================================================ */
const Scene07FiveLinesCode: React.FC<SceneContextProps> = ({ cueFrames }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();

  const c0 = cueFrames[0] ?? 0;
  const c1 = cueFrames[1] ?? 72;
  const c2 = cueFrames[2] ?? 160;
  const c3 = cueFrames[3] ?? 259;
  const c4 = cueFrames[4] ?? 345;

  const p0 = useCueSpring(frame, fps, c0);
  const p1 = useCueSpring(frame, fps, c1);
  const p3 = useCueSpring(frame, fps, c3);
  const p4 = useCueSpring(frame, fps, c4);

  const highlightCreate = frame >= c1 && frame < c3;
  const highlightMove = frame >= c3 && frame < c4;
  const highlightBlocked = frame >= c4;

  const codeLines = [
    { num: "1", text: "fn main() {", tone: WB.textSecondary, active: false, err: false },
    { num: "2", text: '    let s1 = String::from("Rust");', tone: WB.slateBlue, active: highlightCreate, err: false },
    { num: "3", text: "    let s2 = s1;", tone: WB.amber, active: highlightMove, err: false },
    { num: "4", text: '    println!("{}", s1);', tone: WB.coral, active: highlightBlocked, err: highlightBlocked },
    { num: "5", text: "}", tone: WB.textSecondary, active: false, err: false },
  ];

  return (
    <div style={{ display: "flex", flexDirection: "column" }}>
      <CategoryPill
        label="DEMO THỰC TẾ • RUST"
        accent={WB.slateBlue}
        bg={WB.slateBlueSoft}
        progress={p0}
      />
      <SceneHeading text="5 Dòng Code Chặn Bug Sớm" progress={p0} accent={WB.slateBlue} />

      {/* Code Window */}
      <div
        style={{
          backgroundColor: WB.terminalBg,
          border: `2px solid ${highlightBlocked ? WB.coral : WB.border}`,
          borderRadius: 22,
          overflow: "hidden",
          marginBottom: 26,
          opacity: p0,
          transform: `translateY(${interpolate(p0, [0, 1], [24, 0])}px)`,
        }}
      >
        <div
          style={{
            backgroundColor: WB.surface,
            padding: "14px 22px",
            borderBottom: `1px solid ${WB.border}`,
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
          }}
        >
          <div style={{ display: "flex", gap: 10 }}>
            <span style={{ width: 14, height: 14, borderRadius: 7, backgroundColor: WB.coral }} />
            <span style={{ width: 14, height: 14, borderRadius: 7, backgroundColor: WB.amber }} />
            <span style={{ width: 14, height: 14, borderRadius: 7, backgroundColor: WB.sage }} />
          </div>
          <span style={{ fontFamily: MONO_FONT, fontSize: 22, color: WB.textMuted }}>
            src/main.rs
          </span>
        </div>

        <div style={{ padding: "22px 20px", display: "flex", flexDirection: "column", gap: 10 }}>
          {codeLines.map((line) => (
            <div
              key={line.num}
              style={{
                display: "flex",
                alignItems: "center",
                gap: 16,
                padding: "10px 14px",
                borderRadius: 12,
                backgroundColor: line.err
                  ? WB.coralSoft
                  : line.active
                    ? "rgba(245, 192, 79, 0.14)"
                    : "transparent",
                borderLeft: `4px solid ${
                  line.err ? WB.coral : line.active ? WB.amber : "transparent"
                }`,
              }}
            >
              <span style={{ fontFamily: MONO_FONT, fontSize: 24, color: WB.textMuted, width: 24 }}>
                {line.num}
              </span>
              <span
                style={{
                  fontFamily: MONO_FONT,
                  fontSize: 27,
                  fontWeight: line.active || line.err ? 800 : 600,
                  color: line.err ? WB.coral : line.tone,
                  whiteSpace: "pre",
                }}
              >
                {line.text}
              </span>
            </div>
          ))}
        </div>
      </div>

      {/* Live Ownership Memory Diagram (Vertical) */}
      <div
        style={{
          backgroundColor: WB.surface,
          border: `2px solid ${WB.border}`,
          borderRadius: 22,
          padding: "24px 28px",
          opacity: p1,
        }}
      >
        <div
          style={{
            fontFamily: MONO_FONT,
            fontSize: 22,
            color: WB.textMuted,
            marginBottom: 18,
            fontWeight: 700,
          }}
        >
          TRẠNG THÁI QUYỀN SỞ HỮU (MEMORY)
        </div>

        <div style={{ display: "flex", gap: 18, marginBottom: 18 }}>
          <div
            style={{
              flex: 1,
              padding: "18px 20px",
              borderRadius: 16,
              backgroundColor: frame >= c3 ? WB.terminalBg : WB.slateBlueSoft,
              border: `2px solid ${
                highlightBlocked ? WB.coral : frame >= c3 ? WB.borderSubtle : WB.slateBlue
              }`,
              textAlign: "center",
            }}
          >
            <div
              style={{
                fontFamily: MONO_FONT,
                fontSize: 30,
                fontWeight: 900,
                color: highlightBlocked ? WB.coral : frame >= c3 ? WB.textMuted : WB.slateBlue,
                textDecoration: frame >= c3 ? "line-through" : "none",
              }}
            >
              s1
            </div>
            <div style={{ fontSize: 22, color: highlightBlocked ? WB.coral : WB.textMuted, marginTop: 6 }}>
              {highlightBlocked ? "BỊ CHẶN!" : frame >= c3 ? "ĐÃ CHUYỂN" : "CHỦ SỞ HỮU"}
            </div>
          </div>

          <div
            style={{
              flex: 1,
              padding: "18px 20px",
              borderRadius: 16,
              backgroundColor: frame >= c3 ? WB.sageSoft : WB.terminalBg,
              border: `2px solid ${frame >= c3 ? WB.sage : WB.borderSubtle}`,
              textAlign: "center",
              opacity: frame >= c2 ? 1 : 0.4,
            }}
          >
            <div
              style={{
                fontFamily: MONO_FONT,
                fontSize: 30,
                fontWeight: 900,
                color: frame >= c3 ? WB.sage : WB.textMuted,
              }}
            >
              s2
            </div>
            <div style={{ fontSize: 22, color: frame >= c3 ? WB.sage : WB.textMuted, marginTop: 6 }}>
              {frame >= c3 ? "CHỦ MỚI ✓" : "CHỜ GÁN"}
            </div>
          </div>
        </div>

        <div
          style={{
            backgroundColor: WB.terminalBg,
            border: `2px solid ${WB.amber}`,
            borderRadius: 14,
            padding: "16px 20px",
            textAlign: "center",
            fontFamily: MONO_FONT,
            fontSize: 28,
            fontWeight: 800,
            color: WB.amber,
            transform: `scale(${interpolate(p3, [0, 1], [0.97, 1])})`,
          }}
        >
          Heap: &quot;Rust&quot;
        </div>
      </div>

      {highlightBlocked ? (
        <div
          style={{
            marginTop: 22,
            backgroundColor: WB.coralSoft,
            border: `2px solid ${WB.coral}`,
            borderRadius: 16,
            padding: "18px 24px",
            textAlign: "center",
            fontSize: 28,
            fontWeight: 800,
            color: WB.coral,
            opacity: p4,
          }}
        >
          ✗ Dòng in s1 bị chặn ngay lập tức!
        </div>
      ) : null}
    </div>
  );
};

/* ============================================================================
 * SCENE 8 (103.77s -> 115.61s): Trình Biên Dịch Báo Lỗi Rõ
 * ============================================================================ */
const Scene08CompilerError: React.FC<SceneContextProps> = ({ cueFrames }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();

  const c0 = cueFrames[0] ?? 0;
  const c1 = cueFrames[1] ?? 30;
  const c2 = cueFrames[2] ?? 174;
  const c3 = cueFrames[3] ?? 292;

  const p0 = useCueSpring(frame, fps, c0);
  const p1 = useCueSpring(frame, fps, c1);
  const p2 = useCueSpring(frame, fps, c2);
  const p3 = useCueSpring(frame, fps, c3);

  return (
    <div style={{ display: "flex", flexDirection: "column" }}>
      <CategoryPill
        label="RUSTC DIAGNOSTICS"
        accent={WB.coral}
        bg={WB.coralSoft}
        progress={p0}
      />
      <SceneHeading text="Trình Biên Dịch Báo Lỗi Rõ" progress={p0} accent={WB.coral} />

      {/* Rustc Error Terminal */}
      <div
        style={{
          backgroundColor: WB.terminalBg,
          border: `2px solid ${WB.coral}`,
          borderRadius: 22,
          padding: "26px 26px",
          fontFamily: MONO_FONT,
          marginBottom: 26,
          opacity: p1,
          transform: `translateY(${interpolate(p1, [0, 1], [24, 0])}px)`,
        }}
      >
        <div style={{ fontSize: 27, fontWeight: 900, color: WB.coral, marginBottom: 10 }}>
          error[E0382]: borrow of moved value: `s1`
        </div>
        <div style={{ fontSize: 23, color: WB.slateBlue, marginBottom: 16 }}>
          --&gt; src/main.rs:4:20
        </div>
        <div style={{ fontSize: 24, color: WB.textSecondary, lineHeight: 1.55 }}>
          <div>3 |     let s2 = s1;</div>
          <div style={{ color: WB.amber, fontWeight: 800 }}>
            {"  |              -- value moved here"}
          </div>
          <div style={{ color: WB.coral, fontWeight: 800, marginTop: 6 }}>
            4 |     println!(&quot;{"{}"}&quot;, s1);
          </div>
          <div style={{ color: WB.coral }}>
            {"  |                    ^^ borrowed after move"}
          </div>
        </div>
      </div>

      {/* Local vs Midnight Server */}
      <div
        style={{
          display: "flex",
          flexDirection: "column",
          gap: 18,
          opacity: p2,
          transform: `translateY(${interpolate(p2, [0, 1], [24, 0])}px)`,
        }}
      >
        <div
          style={{
            backgroundColor: WB.surface,
            border: `2px solid ${WB.coral}`,
            borderRadius: 18,
            padding: "20px 26px",
            fontSize: 28,
            fontWeight: 700,
            color: WB.textMuted,
            textDecoration: "line-through",
          }}
        >
          Lỗi lọt lên máy chủ Production lúc nửa đêm
        </div>

        <div
          style={{
            backgroundColor: WB.sageSoft,
            border: `2px solid ${WB.sage}`,
            borderRadius: 18,
            padding: "22px 26px",
            fontSize: 29,
            fontWeight: 800,
            color: WB.sage,
          }}
        >
          ✓ Chặn đứng Use-after-free 100% ngay trên máy bạn
        </div>
      </div>

      {/* Fix hint badge */}
      <div
        style={{
          marginTop: 22,
          backgroundColor: WB.amberSoft,
          border: `2px solid ${WB.amber}`,
          borderRadius: 18,
          padding: "20px 26px",
          fontSize: 27,
          fontWeight: 800,
          color: WB.amber,
          textAlign: "center",
          opacity: p3,
          transform: `scale(${interpolate(p3, [0, 1], [0.94, 1])})`,
        }}
      >
        Kèm gợi ý sửa lỗi chi tiết &amp; dễ hiểu
      </div>
    </div>
  );
};

/* ============================================================================
 * SCENE 9 (115.61s -> 128.54s): Cái Giá Phải Trả Của Rust
 * ============================================================================ */
const Scene09Tradeoffs: React.FC<SceneContextProps> = ({ cueFrames }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();

  const c0 = cueFrames[0] ?? 0;
  const c1 = cueFrames[1] ?? 59;
  const c2 = cueFrames[2] ?? 125;
  const c3 = cueFrames[3] ?? 233;

  const p0 = useCueSpring(frame, fps, c0);
  const p1 = useCueSpring(frame, fps, c1);
  const curveDraw = useDrawProgress(frame, c1 + 4, 34);
  const p2 = useCueSpring(frame, fps, c2);
  const p3 = useCueSpring(frame, fps, c3);
  const barDraw = useDrawProgress(frame, c3 + 6, 32);

  return (
    <div style={{ display: "flex", flexDirection: "column" }}>
      <CategoryPill
        label="CÚ NGOẶT • KHÔNG PHÉP MÀU MIỄN PHÍ"
        accent={WB.terracotta}
        bg={WB.terracottaSoft}
        progress={p0}
      />
      <SceneHeading text="Cái Giá Phải Trả Của Rust" progress={p0} accent={WB.terracotta} />

      {/* Steep Learning Curve SVG Card */}
      <div
        style={{
          backgroundColor: WB.surface,
          border: `2px solid ${WB.terracotta}`,
          borderRadius: 22,
          padding: "24px 28px",
          marginBottom: 22,
          opacity: p1,
          transform: `translateY(${interpolate(p1, [0, 1], [24, 0])}px)`,
        }}
      >
        <div style={{ fontSize: 30, fontWeight: 800, color: WB.textPrimary, marginBottom: 14 }}>
          1. Đường cong học tập rất dốc
        </div>
        <svg width="100%" height={170} viewBox="0 0 760 170">
          <line x1={30} y1={145} x2={740} y2={145} stroke={WB.border} strokeWidth={2} />
          <line x1={30} y1={15} x2={30} y2={145} stroke={WB.border} strokeWidth={2} />
          {/* Gentle curve (Python/Go) */}
          <path
            d="M 30 140 Q 260 118 720 82"
            fill="none"
            stroke={WB.slateBlue}
            strokeWidth={4}
            strokeDasharray="10 8"
            opacity={0.75}
          />
          {/* Steep curve (Rust) */}
          <path
            d="M 30 142 C 130 138, 175 26, 310 24 C 460 22, 580 22, 720 22"
            fill="none"
            stroke={WB.terracotta}
            strokeWidth={6}
            strokeLinecap="round"
            strokeDasharray={920}
            strokeDashoffset={920 * (1 - curveDraw)}
          />
          <text x={520} y={48} fill={WB.terracotta} fontSize={24} fontWeight={800}>
            Rust (dốc tuần đầu)
          </text>
          <text x={520} y={118} fill={WB.slateBlue} fontSize={22} fontWeight={700}>
            Go / Python
          </text>
        </svg>
      </div>

      {/* Borrow Checker Friction */}
      <div
        style={{
          backgroundColor: WB.surface,
          border: `2px solid ${WB.border}`,
          borderLeft: `6px solid ${WB.amber}`,
          borderRadius: 18,
          padding: "22px 26px",
          marginBottom: 22,
          opacity: p2,
          transform: `translateX(${interpolate(p2, [0, 1], [28, 0])}px)`,
        }}
      >
        <div style={{ fontSize: 30, fontWeight: 800, color: WB.amber }}>
          2. Tranh cãi với Borrow Checker
        </div>
        <div style={{ fontSize: 25, color: WB.textSecondary, marginTop: 8 }}>
          Những tuần đầu liên tục bị trình biên dịch bắt sửa
        </div>
      </div>

      {/* Compile Time Comparison */}
      <div
        style={{
          backgroundColor: WB.surface,
          border: `2px solid ${WB.border}`,
          borderRadius: 20,
          padding: "24px 28px",
          opacity: p3,
          transform: `translateY(${interpolate(p3, [0, 1], [24, 0])}px)`,
        }}
      >
        <div style={{ fontSize: 30, fontWeight: 800, color: WB.textPrimary, marginBottom: 18 }}>
          3. Thời gian biên dịch lâu hơn
        </div>

        <div style={{ marginBottom: 14 }}>
          <div style={{ fontFamily: MONO_FONT, fontSize: 22, color: WB.slateBlue, marginBottom: 6 }}>
            Go / Ngôn ngữ thông dịch
          </div>
          <div style={{ height: 20, borderRadius: 10, backgroundColor: WB.terminalBg }}>
            <div
              style={{
                width: `${28 * barDraw}%`,
                height: "100%",
                borderRadius: 10,
                backgroundColor: WB.slateBlue,
              }}
            />
          </div>
        </div>

        <div>
          <div style={{ fontFamily: MONO_FONT, fontSize: 22, color: WB.terracotta, marginBottom: 6 }}>
            Rust (rustc kiểm tra sâu)
          </div>
          <div style={{ height: 20, borderRadius: 10, backgroundColor: WB.terminalBg }}>
            <div
              style={{
                width: `${86 * barDraw}%`,
                height: "100%",
                borderRadius: 10,
                backgroundColor: WB.terracotta,
              }}
            />
          </div>
        </div>
      </div>
    </div>
  );
};

/* ============================================================================
 * SCENE 10 (128.54s -> 143.11s): Thực Chiến & Lộ Trình 30 Tập
 * ============================================================================ */
const Scene10ProductionRoadmap: React.FC<SceneContextProps> = ({ cueFrames }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();

  const c0 = cueFrames[0] ?? 0;
  const c1 = cueFrames[1] ?? 96;
  const c2 = cueFrames[2] ?? 207;
  const c3 = cueFrames[3] ?? 286;
  const c4 = cueFrames[4] ?? 353;

  const p0 = useCueSpring(frame, fps, c0);
  const p1 = useCueSpring(frame, fps, c1);
  const p2 = useCueSpring(frame, fps, c2);
  const p3 = useCueSpring(frame, fps, c3);
  const p4 = useCueSpring(frame, fps, c4);

  const proofs = [
    {
      name: "Discord",
      metric: "Xóa sổ giật latency",
      desc: "Chuyển dịch vụ lõi sang Rust, loại bỏ GC pause",
      accent: WB.slateBlue,
      progress: p1,
    },
    {
      name: "Cloudflare",
      metric: "Hàng triệu req/s",
      desc: "Xử lý hàng triệu kết nối mỗi giây ổn định",
      accent: WB.amber,
      progress: p2,
    },
    {
      name: "Linux Kernel",
      metric: "Tích hợp vào lõi",
      desc: "Chính thức đưa Rust vào nhân hệ điều hành",
      accent: WB.sage,
      progress: p3,
    },
  ];

  return (
    <div style={{ display: "flex", flexDirection: "column" }}>
      <CategoryPill
        label="THỰC CHIẾN PRODUCTION"
        accent={WB.sage}
        bg={WB.sageSoft}
        progress={p0}
      />
      <SceneHeading text="Thực Chiến & Lộ Trình 30 Tập" progress={p0} accent={WB.sage} />

      <div style={{ display: "flex", flexDirection: "column", gap: 20 }}>
        {proofs.map((item) => (
          <div
            key={item.name}
            style={{
              backgroundColor: WB.surface,
              border: `2px solid ${WB.border}`,
              borderLeft: `8px solid ${item.accent}`,
              borderRadius: 20,
              padding: "22px 26px",
              opacity: item.progress,
              transform: `translateX(${interpolate(item.progress, [0, 1], [-32, 0])}px)`,
            }}
          >
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
              <span style={{ fontSize: 34, fontWeight: 900, color: WB.textPrimary }}>
                {item.name}
              </span>
              <span
                style={{
                  padding: "6px 14px",
                  borderRadius: 10,
                  backgroundColor: WB.terminalBg,
                  border: `1.5px solid ${item.accent}`,
                  fontFamily: MONO_FONT,
                  fontSize: 22,
                  fontWeight: 800,
                  color: item.accent,
                }}
              >
                {item.metric}
              </span>
            </div>
            <div style={{ fontSize: 25, color: WB.textSecondary, marginTop: 10 }}>
              {item.desc}
            </div>
          </div>
        ))}
      </div>

      {/* 30-Episode Roadmap Banner */}
      <div
        style={{
          marginTop: 28,
          backgroundColor: WB.amberSoft,
          border: `2px solid ${WB.amber}`,
          borderRadius: 20,
          padding: "24px 28px",
          textAlign: "center",
          opacity: p4,
          transform: `scale(${interpolate(p4, [0, 1], [0.92, 1])})`,
        }}
      >
        <div style={{ fontFamily: MONO_FONT, fontSize: 36, fontWeight: 900, color: WB.amber }}>
          CHUỖI 30 TẬP HỌC RUST
        </div>
        <div style={{ fontSize: 26, fontWeight: 700, color: WB.textPrimary, marginTop: 8 }}>
          Đi từ con số 0 → Tự tin viết hệ thống thực tế
        </div>
      </div>
    </div>
  );
};

/* ============================================================================
 * SCENE 11 (143.11s -> 154.51s): Tư Duy Phần Mềm Bền Vững
 * ============================================================================ */
const Scene11Outro: React.FC<SceneContextProps> = ({ cueFrames }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();

  const c0 = cueFrames[0] ?? 0;
  const c1 = cueFrames[1] ?? 77;
  const c2 = cueFrames[2] ?? 182;
  const c3 = cueFrames[3] ?? 247;

  const p0 = useCueSpring(frame, fps, c0);
  const p1 = useCueSpring(frame, fps, c1);
  const p2 = useCueSpring(frame, fps, c2);
  const p3 = useCueSpring(frame, fps, c3);

  return (
    <div style={{ display: "flex", flexDirection: "column" }}>
      <CategoryPill
        label="TỔNG KẾT TẬP 01"
        accent={WB.amber}
        bg={WB.amberSoft}
        progress={p0}
      />
      <SceneHeading text="Tư Duy Phần Mềm Bền Vững" progress={p0} accent={WB.amber} />

      <div
        style={{
          backgroundColor: WB.surface,
          border: `2px solid ${WB.border}`,
          borderRadius: 22,
          padding: "28px 30px",
          marginBottom: 24,
          opacity: p0,
          transform: `translateY(${interpolate(p0, [0, 1], [24, 0])}px)`,
        }}
      >
        <div style={{ fontSize: 32, fontWeight: 800, color: WB.textSecondary, marginBottom: 18 }}>
          Rust không chỉ là một cú pháp mới.
        </div>
        <div
          style={{
            fontSize: 38,
            fontWeight: 900,
            lineHeight: 1.3,
            color: WB.amber,
            opacity: p1,
            transform: `translateY(${interpolate(p1, [0, 1], [18, 0])}px)`,
          }}
        >
          Đó là tư duy thiết kế phần mềm chặt chẽ và bền vững ngay từ gốc.
        </div>
      </div>

      {/* Next Episode Card */}
      <div
        style={{
          backgroundColor: WB.surfaceElevated,
          border: `2px solid ${WB.sage}`,
          borderRadius: 22,
          padding: "28px 30px",
          marginBottom: 24,
          opacity: p2,
          transform: `translateY(${interpolate(p2, [0, 1], [24, 0])}px)`,
        }}
      >
        <div
          style={{
            fontFamily: MONO_FONT,
            fontSize: 22,
            fontWeight: 800,
            color: WB.sage,
            letterSpacing: "0.08em",
            marginBottom: 10,
          }}
        >
          HẸN GẶP Ở TẬP 02
        </div>
        <div style={{ fontSize: 34, fontWeight: 900, color: WB.textPrimary, lineHeight: 1.25 }}>
          Cài Đặt Công Cụ &amp; Chạy Dòng Code Rust Đầu Tiên
        </div>
      </div>

      {/* Follow / Subscribe CTA */}
      <div
        style={{
          backgroundColor: WB.amber,
          color: WB.canvasBg,
          borderRadius: 18,
          padding: "22px 28px",
          textAlign: "center",
          fontSize: 30,
          fontWeight: 900,
          opacity: p3,
          transform: `scale(${interpolate(p3, [0, 1], [0.92, 1])})`,
        }}
      >
        Đăng ký kênh để học trọn bộ 30 ngày Rust →
      </div>
    </div>
  );
};

/* ============================================================================
 * Fallback cues per slide (seconds relative to each slide's startSecs)
 * ============================================================================ */
const FALLBACK_CUE_OFFSETS: number[][] = [
  [0.0, 4.35, 5.95, 10.51],
  [0.0, 2.59, 6.17, 9.86],
  [0.0, 3.97, 7.34, 9.71],
  [0.0, 2.12, 6.62, 9.93],
  [0.0, 3.21, 7.57, 10.72],
  [0.0, 2.34, 3.93, 7.01, 9.64],
  [0.0, 4.57, 7.39, 9.88],
  [0.0, 2.41, 5.32, 8.63, 11.50],
  [0.0, 0.99, 5.81, 9.73],
  [0.0, 1.97, 4.16, 7.77],
  [0.0, 3.19, 6.90, 9.54, 11.77],
  [0.0, 2.58, 6.06, 8.22],
];

/**
 * Bespoke 9:16 Vertical Remotion composition (1080x1920 @ 30fps)
 * Episode 01: "Vì Sao Rust Là Tương Lai? Giải Mã Nghịch Lý Tốc Độ & An Toàn Bộ Nhớ"
 * Style: Dark Engineering Whiteboard — Sentence-Synced Kinetic Micro-Scenes, Clean Canvas.
 */
export const GeneratedEpisodeVertical: React.FC<AutoEpisodeProps> = (props) => {
  useVietnameseFont();
  const frame = useCurrentFrame();
  const { fps, durationInFrames } = useVideoConfig();

  const slideCount = Math.max(
    FALLBACK_SLIDE_TIMINGS.length,
    props.slides ? props.slides.length : 0,
  );

  // Build exact 1:1 slide windows from props.slides[].startSecs/endSecs or fallback timings
  const slideWindows = Array.from({ length: slideCount }, (_, idx) => {
    const slide = props.slides?.[idx];
    const fallback = FALLBACK_SLIDE_TIMINGS[idx] ?? {
      startSecs: idx * 12,
      endSecs: (idx + 1) * 12,
    };
    const startSecs =
      typeof slide?.startSecs === "number" && Number.isFinite(slide.startSecs)
        ? slide.startSecs
        : fallback.startSecs;
    const rawEndSecs =
      typeof slide?.endSecs === "number" && Number.isFinite(slide.endSecs)
        ? slide.endSecs
        : fallback.endSecs;

    const from = Math.max(0, Math.round(startSecs * fps));
    const isLast = idx === slideCount - 1;
    const nextSlide = props.slides?.[idx + 1];
    const nextFallback = FALLBACK_SLIDE_TIMINGS[idx + 1];
    const nextStartSecs =
      typeof nextSlide?.startSecs === "number" && Number.isFinite(nextSlide.startSecs)
        ? nextSlide.startSecs
        : nextFallback?.startSecs ?? rawEndSecs;

    const endFrame = isLast
      ? Math.max(durationInFrames, Math.round(rawEndSecs * fps))
      : Math.max(from + 15, Math.round(nextStartSecs * fps));

    const cueFrames = resolveCueFrames(
      props.subtitles,
      startSecs,
      rawEndSecs,
      FALLBACK_CUE_OFFSETS[idx] ?? [0],
      fps,
    );

    return {
      idx,
      from,
      durationInFrames: Math.max(15, endFrame - from),
      cueFrames,
    };
  });

  // Subtle SFX cues synced to scene transitions and key reveals
  const sfxCues: SfxCue[] = slideWindows.flatMap((win) => {
    const cues: SfxCue[] = [
      {
        frame: Math.max(0, win.from),
        sound: win.idx === slideCount - 1 ? "chime" : "mallet",
      },
    ];
    if (win.cueFrames.length > 2 && win.cueFrames[2] > 18) {
      cues.push({
        frame: win.from + win.cueFrames[2],
        sound: win.idx === 0 || win.idx === 7 || win.idx === 8 ? "ding" : "pop",
      });
    }
    return cues;
  });

  // Slow continuous blueprint grid drift
  const gridOffsetX = interpolate(frame, [0, Math.max(1, durationInFrames)], [0, -WB.gridSize * 2], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });
  const gridOffsetY = interpolate(frame, [0, Math.max(1, durationInFrames)], [0, -WB.gridSize * 2], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });

  const progressPct = Math.min(100, Math.max(0, (frame / Math.max(1, durationInFrames)) * 100));

  const renderScene = (idx: number, cueFrames: number[], dur: number): React.ReactNode => {
    const sceneProps: SceneContextProps = { cueFrames, durationInFrames: dur };
    switch (idx) {
      case 0:
        return <Scene00MemoryHook {...sceneProps} />;
      case 1:
        return <Scene01Paradox {...sceneProps} />;
      case 2:
        return <Scene02ManualMemory {...sceneProps} />;
      case 3:
        return <Scene03GarbageCollector {...sceneProps} />;
      case 4:
        return <Scene04CracksVs {...sceneProps} />;
      case 5:
        return <Scene05CompileTime {...sceneProps} />;
      case 6:
        return <Scene06Ownership {...sceneProps} />;
      case 7:
        return <Scene07FiveLinesCode {...sceneProps} />;
      case 8:
        return <Scene08CompilerError {...sceneProps} />;
      case 9:
        return <Scene09Tradeoffs {...sceneProps} />;
      case 10:
        return <Scene10ProductionRoadmap {...sceneProps} />;
      case 11:
      default:
        return <Scene11Outro {...sceneProps} />;
    }
  };

  return (
    <AbsoluteFill
      style={{
        backgroundColor: WB.canvasBg,
        color: WB.textPrimary,
        fontFamily: vietnameseFontFamily,
        overflow: "hidden",
      }}
    >
      {/* Subtle Engineering Blueprint Grid with continuous drift */}
      <AbsoluteFill
        style={{
          backgroundImage: `linear-gradient(${WB.gridLine} 1px, transparent 1px), linear-gradient(90deg, ${WB.gridLine} 1px, transparent 1px)`,
          backgroundSize: `${WB.gridSize}px ${WB.gridSize}px`,
          backgroundPosition: `${gridOffsetX}px ${gridOffsetY}px`,
        }}
      />

      {/* Narration Audio */}
      {props.audioPath ? <Audio src={staticFile(props.audioPath)} /> : null}

      {/* Synthesized SFX Track */}
      <SfxTrack cues={sfxCues} />

      {/* 1:1 Slide Sequences */}
      {slideWindows.slice(0, 12).map((win) => (
        <Sequence key={win.idx} from={win.from} durationInFrames={win.durationInFrames}>
          <SceneShell durationInFrames={win.durationInFrames}>
            {renderScene(win.idx, win.cueFrames, win.durationInFrames)}
          </SceneShell>
        </Sequence>
      ))}

      {/* Clean Canvas: 3px Bottom Progress Bar Only */}
      <div
        style={{
          position: "absolute",
          left: 0,
          right: 0,
          bottom: 0,
          height: 3,
          backgroundColor: "rgba(255, 255, 255, 0.06)",
          zIndex: 50,
        }}
      >
        <div
          style={{
            width: `${progressPct}%`,
            height: "100%",
            background: `linear-gradient(90deg, ${WB.amber} 0%, ${WB.terracotta} 100%)`,
          }}
        />
      </div>
    </AbsoluteFill>
  );
};
