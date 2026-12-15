import React from "react";
import { AbsoluteFill } from "remotion";
import { MONO_FONT, WB } from "./theme";
import { EpisodeThumbnailProps } from "./types";
import { useVietnameseFont, vietnameseFontFamily } from "./useVietnameseFont";

const TAG_PALETTE = [
  { bg: WB.amber, fg: WB.canvasBg, border: WB.amber },
  { bg: WB.terracottaSoft, fg: WB.terracotta, border: WB.terracotta },
  { bg: WB.slateBlueSoft, fg: WB.slateBlue, border: WB.slateBlue },
] as const;

function computeTitleFontSize(title: string): number {
  const len = title.trim().length;
  if (len <= 24) return 86;
  if (len <= 38) return 74;
  if (len <= 56) return 64;
  if (len <= 76) return 56;
  return 50;
}

function formatCodePreviewLines(code: string): string[] {
  return code
    .split(/\r?\n/)
    .map((line) => line.replace(/\t/g, "  "))
    .filter((line) => line.trim().length > 0)
    .slice(0, 7)
    .map((line) => (line.length > 34 ? `${line.slice(0, 31)}...` : line));
}

function highlightCodeLineColor(line: string): string {
  const lower = line.toLowerCase();
  if (lower.includes("error") || lower.includes("panic") || lower.includes("fail")) {
    return WB.coral;
  }
  if (lower.includes("ok") || lower.includes("help") || lower.includes("pass") || lower.startsWith("//")) {
    return WB.sage;
  }
  if (
    lower.includes("fn ") ||
    lower.includes("pub ") ||
    lower.includes("async ") ||
    lower.includes("const ") ||
    lower.includes("return ")
  ) {
    return WB.amber;
  }
  return WB.textPrimary;
}

const NodeArchitectureMotif: React.FC = () => {
  return (
    <div
      style={{
        width: "100%",
        height: "100%",
        display: "flex",
        alignItems: "center",
        justifyContent: "center",
        position: "relative",
      }}
    >
      <svg
        width="390"
        height="420"
        viewBox="0 0 390 420"
        fill="none"
        xmlns="http://www.w3.org/2000/svg"
      >
        <defs>
          <linearGradient id="edgeAmber" x1="0" y1="0" x2="1" y2="1">
            <stop offset="0%" stopColor={WB.amber} stopOpacity="0.95" />
            <stop offset="100%" stopColor={WB.terracotta} stopOpacity="0.85" />
          </linearGradient>
          <linearGradient id="edgeBlue" x1="0" y1="0" x2="1" y2="1">
            <stop offset="0%" stopColor={WB.slateBlue} stopOpacity="0.85" />
            <stop offset="100%" stopColor={WB.sage} stopOpacity="0.85" />
          </linearGradient>
        </defs>

        {/* Connector paths */}
        <path
          d="M95 104 C170 104, 155 210, 235 210"
          stroke="url(#edgeAmber)"
          strokeWidth="4"
          strokeLinecap="round"
        />
        <path
          d="M95 316 C170 316, 155 210, 235 210"
          stroke="url(#edgeBlue)"
          strokeWidth="4"
          strokeLinecap="round"
        />
        <path
          d="M295 210 L355 210"
          stroke={WB.amber}
          strokeWidth="4"
          strokeDasharray="8 8"
          strokeLinecap="round"
        />

        {/* Top-left node */}
        <rect
          x="24"
          y="60"
          width="110"
          height="88"
          rx="18"
          fill={WB.surface}
          stroke={WB.amber}
          strokeWidth="2.5"
        />
        <circle cx="52" cy="92" r="10" fill={WB.amber} />
        <rect x="74" y="84" width="42" height="10" rx="5" fill={WB.textPrimary} fillOpacity="0.85" />
        <rect x="44" y="114" width="70" height="8" rx="4" fill={WB.textMuted} fillOpacity="0.55" />

        {/* Bottom-left node */}
        <rect
          x="24"
          y="272"
          width="110"
          height="88"
          rx="18"
          fill={WB.surface}
          stroke={WB.slateBlue}
          strokeWidth="2.5"
        />
        <circle cx="52" cy="304" r="10" fill={WB.slateBlue} />
        <rect x="74" y="296" width="42" height="10" rx="5" fill={WB.textPrimary} fillOpacity="0.85" />
        <rect x="44" y="326" width="70" height="8" rx="4" fill={WB.textMuted} fillOpacity="0.55" />

        {/* Center-right core node */}
        <rect
          x="200"
          y="150"
          width="150"
          height="120"
          rx="22"
          fill={WB.surfaceElevated}
          stroke={WB.terracotta}
          strokeWidth="3"
        />
        <rect x="224" y="178" width="46" height="14" rx="7" fill={WB.terracotta} />
        <rect x="224" y="206" width="102" height="12" rx="6" fill={WB.textPrimary} />
        <rect x="224" y="232" width="78" height="10" rx="5" fill={WB.amber} fillOpacity="0.85" />

        {/* Accent orbital dots */}
        <circle cx="176" cy="152" r="7" fill={WB.amber} />
        <circle cx="176" cy="268" r="7" fill={WB.sage} />
        <circle cx="358" cy="210" r="8" fill={WB.amber} />
      </svg>
    </div>
  );
};

export const EpisodeThumbnail: React.FC<EpisodeThumbnailProps> = ({
  title,
  highlightTags = [],
  codeSnippet,
}) => {
  useVietnameseFont();

  const displayTitle = title.trim() || "Auto YouTube Episode";
  const fontSize = computeTitleFontSize(displayTitle);
  const cleanTags = highlightTags
    .map((t) => t.trim())
    .filter((t) => t.length > 0)
    .slice(0, 3);
  const codeLines = codeSnippet ? formatCodePreviewLines(codeSnippet) : [];

  return (
    <AbsoluteFill
      style={{
        backgroundColor: WB.canvasBg,
        fontFamily: vietnameseFontFamily,
        overflow: "hidden",
        position: "relative",
      }}
    >
      {/* 64px Dark Engineering Blueprint Grid */}
      <div
        style={{
          position: "absolute",
          inset: 0,
          backgroundImage: `linear-gradient(to right, ${WB.gridLine} 1px, transparent 1px), linear-gradient(to bottom, ${WB.gridLine} 1px, transparent 1px)`,
          backgroundSize: `${WB.gridSize}px ${WB.gridSize}px`,
        }}
      />

      {/* Warm Amber & Terracotta Atmospheric Glows */}
      <div
        style={{
          position: "absolute",
          top: -160,
          left: -120,
          width: 680,
          height: 680,
          borderRadius: "50%",
          background:
            "radial-gradient(circle, rgba(245, 192, 79, 0.24) 0%, rgba(245, 192, 79, 0.06) 45%, transparent 72%)",
        }}
      />
      <div
        style={{
          position: "absolute",
          bottom: -180,
          right: -90,
          width: 640,
          height: 640,
          borderRadius: "50%",
          background:
            "radial-gradient(circle, rgba(217, 119, 87, 0.28) 0%, rgba(217, 119, 87, 0.08) 45%, transparent 72%)",
        }}
      />

      {/* Subtle Left Vertical Accent Bar */}
      <div
        style={{
          position: "absolute",
          left: 0,
          top: 0,
          bottom: 0,
          width: 14,
          background: `linear-gradient(180deg, ${WB.amber} 0%, ${WB.terracotta} 100%)`,
        }}
      />

      {/* Main 2-Column Composition */}
      <div
        style={{
          position: "relative",
          zIndex: 2,
          display: "flex",
          flexDirection: "row",
          alignItems: "center",
          justifyContent: "space-between",
          width: "100%",
          height: "100%",
          padding: "58px 64px 58px 76px",
          gap: 44,
          boxSizing: "border-box",
        }}
      >
        {/* Left: High-Contrast Title + Bold Highlight Badges */}
        <div
          style={{
            flex: "1 1 62%",
            display: "flex",
            flexDirection: "column",
            justifyContent: "center",
            gap: 28,
            minWidth: 0,
          }}
        >
          {cleanTags.length > 0 && (
            <div
              style={{
                display: "flex",
                flexWrap: "wrap",
                gap: 14,
                alignItems: "center",
              }}
            >
              {cleanTags.map((tag, idx) => {
                const palette = TAG_PALETTE[idx % TAG_PALETTE.length];
                return (
                  <div
                    key={`${tag}-${idx}`}
                    style={{
                      backgroundColor: palette.bg,
                      color: palette.fg,
                      border: `2px solid ${palette.border}`,
                      borderRadius: 12,
                      padding: "10px 22px",
                      fontSize: 25,
                      fontWeight: 800,
                      letterSpacing: "0.02em",
                      textTransform: "uppercase",
                      lineHeight: 1.1,
                      boxShadow:
                        idx === 0
                          ? "0 10px 28px rgba(245, 192, 79, 0.25)"
                          : "0 8px 20px rgba(0, 0, 0, 0.28)",
                    }}
                  >
                    {tag}
                  </div>
                );
              })}
            </div>
          )}

          <div
            style={{
              color: WB.textPrimary,
              fontSize,
              fontWeight: 900,
              lineHeight: 1.14,
              letterSpacing: "-0.02em",
              textShadow: "0 6px 28px rgba(0, 0, 0, 0.55)",
              wordBreak: "break-word",
              display: "-webkit-box",
              WebkitLineClamp: 4,
              WebkitBoxOrient: "vertical",
              overflow: "hidden",
            }}
          >
            {displayTitle}
          </div>

          {/* Bold Amber-to-Terracotta Underline Bar */}
          <div
            style={{
              width: 180,
              height: 10,
              borderRadius: 999,
              background: `linear-gradient(90deg, ${WB.amber} 0%, ${WB.terracotta} 100%)`,
              boxShadow: "0 4px 18px rgba(245, 192, 79, 0.35)",
            }}
          />
        </div>

        {/* Right: Graphic Code Window or Engineering Node Motif */}
        <div
          style={{
            flex: "0 0 36%",
            height: "100%",
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
          }}
        >
          {codeLines.length > 0 ? (
            <div
              style={{
                width: "100%",
                backgroundColor: WB.terminalBg,
                border: `2px solid ${WB.border}`,
                borderRadius: 22,
                padding: "24px 26px 28px",
                boxShadow:
                  "0 24px 60px rgba(0, 0, 0, 0.55), 0 0 0 1px rgba(245, 192, 79, 0.14)",
                transform: "rotate(-1.5deg)",
                display: "flex",
                flexDirection: "column",
                gap: 18,
              }}
            >
              {/* Window chrome dots */}
              <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
                <div style={{ width: 14, height: 14, borderRadius: "50%", backgroundColor: WB.coral }} />
                <div style={{ width: 14, height: 14, borderRadius: "50%", backgroundColor: WB.amber }} />
                <div style={{ width: 14, height: 14, borderRadius: "50%", backgroundColor: WB.sage }} />
              </div>

              {/* Code lines */}
              <div
                style={{
                  fontFamily: MONO_FONT,
                  fontSize: 21,
                  lineHeight: 1.55,
                  display: "flex",
                  flexDirection: "column",
                  gap: 6,
                }}
              >
                {codeLines.map((line, i) => (
                  <div
                    key={i}
                    style={{
                      color: highlightCodeLineColor(line),
                      whiteSpace: "pre",
                      overflow: "hidden",
                      textOverflow: "ellipsis",
                      backgroundColor:
                        i === 0 ? "rgba(245, 192, 79, 0.12)" : "transparent",
                      borderLeft:
                        i === 0 ? `3px solid ${WB.amber}` : "3px solid transparent",
                      paddingLeft: 10,
                      borderRadius: 4,
                    }}
                  >
                    {line}
                  </div>
                ))}
              </div>
            </div>
          ) : (
            <NodeArchitectureMotif />
          )}
        </div>
      </div>
    </AbsoluteFill>
  );
};
