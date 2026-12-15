import React from "react";
import { interpolate, spring, useCurrentFrame, useVideoConfig } from "remotion";
import {
  extractPrimaryMetric,
  splitLabelBody,
} from "./sceneClassifier";
import { MONO_FONT, WB } from "./theme";
import { SlideItem } from "./types";

interface SceneProps {
  slide: SlideItem;
  episodeIndex: number;
  slideIndex: number;
  totalSlides: number;
  durationInFrames: number;
}

const SceneHeading: React.FC<{
  heading: string;
  slideIndex: number;
  center?: boolean;
}> = ({ heading, slideIndex, center = false }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const enter =
    slideIndex === 0
      ? 1
      : spring({ frame, fps, config: { damping: 20, stiffness: 120, mass: 0.8 } });

  return (
    <div
      style={{
        display: "flex",
        flexDirection: "column",
        alignItems: center ? "center" : "flex-start",
        textAlign: center ? "center" : "left",
        opacity: enter,
        transform: `translateY(${(1 - enter) * 18}px)`,
      }}
    >
      <h1
        style={{
          margin: 0,
          fontSize: heading.length > 48 ? 48 : 56,
          fontWeight: 900,
          lineHeight: 1.14,
          letterSpacing: "-0.02em",
          color: WB.textPrimary,
          maxWidth: center ? 1400 : 1620,
        }}
      >
        {heading}
      </h1>
    </div>
  );
};

/**
 * 1. HOOK / ECOSYSTEM CHECKLIST CARD (Frame 1 style)
 * Centered matte slate card with geometric icon tiles, crisp rows, and warm amber status pills.
 */
export const HookListScene: React.FC<SceneProps> = ({ slide, slideIndex }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const bullets = slide.bullets.slice(0, 6);

  const cardEnter =
    slideIndex === 0
      ? 1
      : spring({ frame: frame - 3, fps, config: { damping: 20, stiffness: 115 } });

  return (
    <div
      style={{
        display: "flex",
        flexDirection: "column",
        alignItems: "center",
        justifyContent: "center",
        gap: 32,
        height: "100%",
      }}
    >
      <SceneHeading heading={slide.heading} slideIndex={slideIndex} center />

      <div
        style={{
          width: 1220,
          background: WB.surface,
          border: `1.5px solid ${WB.border}`,
          borderRadius: 24,
          padding: "30px 40px",
          display: "flex",
          flexDirection: "column",
          gap: 18,
          boxShadow: "0 24px 60px rgba(0, 0, 0, 0.45)",
          opacity: cardEnter,
          transform: `translateY(${(1 - cardEnter) * 24}px)`,
        }}
      >
        {bullets.map((bullet, idx) => {
          const delay = slideIndex === 0 && idx < 2 ? 0 : 6 + idx * 7;
          const p = spring({
            frame: frame - delay,
            fps,
            config: { damping: 18, stiffness: 125 },
          });
          const { label, body } = splitLabelBody(bullet);
          const tile = WB.iconTiles[idx % WB.iconTiles.length];
          const glyph = (label || body).trim().charAt(0).toUpperCase() || String(idx + 1);
          const pillWidth = interpolate(p, [0, 1], [16, 76], {
            extrapolateLeft: "clamp",
            extrapolateRight: "clamp",
          });

          return (
            <div
              key={idx}
              style={{
                display: "flex",
                alignItems: "center",
                gap: 24,
                padding: "14px 18px",
                borderRadius: 16,
                background: WB.surfaceElevated,
                border: `1px solid ${WB.borderSubtle}`,
                opacity: p,
                transform: `translateX(${(1 - p) * 24}px)`,
              }}
            >
              {/* Colored Icon Tile */}
              <div
                style={{
                  width: 52,
                  height: 52,
                  borderRadius: 12,
                  background: tile.bg,
                  color: tile.fg,
                  display: "flex",
                  alignItems: "center",
                  justifyContent: "center",
                  fontSize: 26,
                  fontWeight: 900,
                  flexShrink: 0,
                }}
              >
                {glyph}
              </div>

              {/* Main row text */}
              <div style={{ flex: 1, display: "flex", flexDirection: "column", gap: 4 }}>
                {label ? (
                  <>
                    <div style={{ fontSize: 26, fontWeight: 800, color: WB.textPrimary }}>
                      {label}
                    </div>
                    <div style={{ fontSize: 22, fontWeight: 600, color: WB.textMuted }}>
                      {body}
                    </div>
                  </>
                ) : (
                  <div style={{ fontSize: 27, fontWeight: 700, color: WB.textPrimary }}>
                    {body}
                  </div>
                )}
              </div>

              {/* Signature Warm Amber Status Pill */}
              <div
                style={{
                  width: pillWidth,
                  height: 16,
                  borderRadius: 999,
                  background: WB.amber,
                  flexShrink: 0,
                }}
              />
            </div>
          );
        })}
      </div>
    </div>
  );
};

/**
 * 2. SPLIT COMPARISON `VS` LAYOUT (Frame 6 style)
 * Two clean dark panels separated by a slate-blue vertical rail and circular coral-red VS badge.
 */
export const ComparisonVsScene: React.FC<SceneProps> = ({ slide, slideIndex }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const bullets = slide.bullets.slice(0, 6);
  const splitAt = Math.max(1, Math.ceil(bullets.length / 2));
  const leftBullets = bullets.slice(0, splitAt);
  const rightBullets = bullets.slice(splitAt);

  // Extract side titles from heading if "A vs B" pattern exists
  const vsMatch = slide.heading.match(/^(.+?)\s+(?:vs\.?|versus|so với)\s+(.+)$/i);
  const leftTitle = vsMatch ? vsMatch[1].trim() : "CÁCH TIẾP CẬN A";
  const rightTitle = vsMatch ? vsMatch[2].trim() : "CÁCH TIẾP CẬN B";

  const leftEnter = spring({ frame: frame - 4, fps, config: { damping: 18, stiffness: 115 } });
  const rightEnter = spring({ frame: frame - 10, fps, config: { damping: 18, stiffness: 115 } });
  const vsPop = spring({ frame: frame - 7, fps, config: { damping: 14, stiffness: 150 } });

  return (
    <div
      style={{
        display: "flex",
        flexDirection: "column",
        justifyContent: "center",
        gap: 32,
        height: "100%",
      }}
    >
      <SceneHeading heading={slide.heading} slideIndex={slideIndex} center />

      <div
        style={{
          display: "flex",
          alignItems: "stretch",
          justifyContent: "center",
          gap: 36,
          flex: 1,
          maxHeight: 560,
        }}
      >
        {/* Left Panel */}
        <div
          style={{
            flex: 1,
            background: WB.surface,
            border: `1.5px solid ${WB.border}`,
            borderTop: `4px solid ${WB.slateBlue}`,
            borderRadius: 22,
            padding: "32px 36px",
            display: "flex",
            flexDirection: "column",
            gap: 20,
            opacity: leftEnter,
            transform: `translateX(${(1 - leftEnter) * -32}px)`,
          }}
        >
          <div
            style={{
              fontSize: 22,
              fontWeight: 900,
              letterSpacing: 1.5,
              color: WB.slateBlue,
              textTransform: "uppercase",
            }}
          >
            {leftTitle}
          </div>
          {leftBullets.map((b, idx) => {
            const { label, body } = splitLabelBody(b);
            const p = spring({ frame: frame - (10 + idx * 7), fps, config: { damping: 18, stiffness: 120 } });
            return (
              <div
                key={idx}
                style={{
                  display: "flex",
                  alignItems: "flex-start",
                  gap: 14,
                  opacity: p,
                  transform: `translateY(${(1 - p) * 14}px)`,
                }}
              >
                <div
                  style={{
                    width: 10,
                    height: 10,
                    borderRadius: 5,
                    marginTop: 12,
                    background: WB.slateBlue,
                    flexShrink: 0,
                  }}
                />
                <div style={{ fontSize: 26, fontWeight: 600, lineHeight: 1.4, color: WB.textSecondary }}>
                  {label ? (
                    <>
                      <span style={{ color: WB.textPrimary, fontWeight: 800 }}>{label}: </span>
                      {body}
                    </>
                  ) : (
                    body
                  )}
                </div>
              </div>
            );
          })}
        </div>

        {/* Center Vertical Slate-Blue Rail + Coral VS Badge */}
        <div
          style={{
            width: 92,
            display: "flex",
            flexDirection: "column",
            alignItems: "center",
            justifyContent: "center",
            position: "relative",
          }}
        >
          <div
            style={{
              position: "absolute",
              top: 24,
              bottom: 24,
              width: 34,
              borderRadius: 17,
              border: `2.5px solid ${WB.slateBlue}`,
              opacity: 0.75,
            }}
          />
          <div
            style={{
              width: 82,
              height: 82,
              borderRadius: 41,
              background: WB.canvasBg,
              border: `3.5px solid ${WB.coral}`,
              display: "flex",
              alignItems: "center",
              justifyContent: "center",
              fontSize: 30,
              fontWeight: 900,
              color: WB.coral,
              letterSpacing: 1,
              zIndex: 2,
              transform: `scale(${vsPop})`,
              boxShadow: "0 12px 32px rgba(0, 0, 0, 0.55)",
            }}
          >
            VS
          </div>
        </div>

        {/* Right Panel */}
        <div
          style={{
            flex: 1,
            background: WB.surface,
            border: `1.5px solid ${WB.border}`,
            borderTop: `4px solid ${WB.terracotta}`,
            borderRadius: 22,
            padding: "32px 36px",
            display: "flex",
            flexDirection: "column",
            gap: 20,
            opacity: rightEnter,
            transform: `translateX(${(1 - rightEnter) * 32}px)`,
          }}
        >
          <div
            style={{
              fontSize: 22,
              fontWeight: 900,
              letterSpacing: 1.5,
              color: WB.terracotta,
              textTransform: "uppercase",
            }}
          >
            {rightTitle}
          </div>
          {(rightBullets.length > 0 ? rightBullets : ["Tối ưu cân bằng giữa hiệu năng và độ tin cậy"]).map(
            (b, idx) => {
              const { label, body } = splitLabelBody(b);
              const p = spring({
                frame: frame - (16 + idx * 7),
                fps,
                config: { damping: 18, stiffness: 120 },
              });
              return (
                <div
                  key={idx}
                  style={{
                    display: "flex",
                    alignItems: "flex-start",
                    gap: 14,
                    opacity: p,
                    transform: `translateY(${(1 - p) * 14}px)`,
                  }}
                >
                  <div
                    style={{
                      width: 10,
                      height: 10,
                      borderRadius: 5,
                      marginTop: 12,
                      background: WB.terracotta,
                      flexShrink: 0,
                    }}
                  />
                  <div style={{ fontSize: 26, fontWeight: 600, lineHeight: 1.4, color: WB.textSecondary }}>
                    {label ? (
                      <>
                        <span style={{ color: WB.textPrimary, fontWeight: 800 }}>{label}: </span>
                        {body}
                      </>
                    ) : (
                      body
                    )}
                  </div>
                </div>
              );
            }
          )}
        </div>
      </div>
    </div>
  );
};

/**
 * 3. NODE & CONNECTOR ARCHITECTURE FLOW (Frame 3 + Frame 4 style)
 * Numbered architectural node cards linked by animated data-flow connectors and terracotta gate accent.
 */
export const NodePipelineScene: React.FC<SceneProps> = ({ slide, slideIndex }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const nodes = slide.bullets.slice(0, 4);
  const packetProgress = (frame % 60) / 60;

  return (
    <div
      style={{
        display: "flex",
        flexDirection: "column",
        justifyContent: "center",
        gap: 36,
        height: "100%",
      }}
    >
      <SceneHeading heading={slide.heading} slideIndex={slideIndex} />

      {/* Top Terracotta Architecture Gate Bar (inspired by Frame 4) */}
      <div
        style={{
          height: 10,
          borderRadius: 6,
          background: `linear-gradient(90deg, ${WB.terracotta} 0%, ${WB.amber} 65%, ${WB.border} 100%)`,
          width: `${interpolate(
            spring({ frame: frame - 3, fps, config: { damping: 20, stiffness: 100 } }),
            [0, 1],
            [0, 100],
            { extrapolateLeft: "clamp", extrapolateRight: "clamp" }
          )}%`,
        }}
      />

      {/* Horizontal Connected Node Cards */}
      <div
        style={{
          display: "flex",
          alignItems: "stretch",
          gap: 0,
          flex: 1,
          maxHeight: 480,
        }}
      >
        {nodes.map((bullet, idx) => {
          const p = spring({
            frame: frame - (6 + idx * 10),
            fps,
            config: { damping: 18, stiffness: 115 },
          });
          const { label, body } = splitLabelBody(bullet);
          const isLast = idx === nodes.length - 1;
          const accent =
            idx === 0 ? WB.slateBlue : isLast ? WB.sage : idx % 2 === 1 ? WB.terracotta : WB.amber;

          return (
            <React.Fragment key={idx}>
              <div
                style={{
                  flex: 1,
                  background: WB.surface,
                  border: `1.5px solid ${WB.border}`,
                  borderRadius: 20,
                  padding: "28px 26px",
                  display: "flex",
                  flexDirection: "column",
                  justifyContent: "space-between",
                  gap: 18,
                  opacity: p,
                  transform: `translateY(${(1 - p) * 26}px)`,
                  boxShadow: "0 18px 44px rgba(0, 0, 0, 0.42)",
                }}
              >
                <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between" }}>
                  <div
                    style={{
                      padding: "6px 14px",
                      borderRadius: 10,
                      background: WB.surfaceElevated,
                      border: `1.5px solid ${accent}`,
                      color: accent,
                      fontFamily: MONO_FONT,
                      fontSize: 20,
                      fontWeight: 800,
                    }}
                  >
                    {String(idx + 1).padStart(2, "0")}
                  </div>
                  <div
                    style={{
                      width: 12,
                      height: 12,
                      borderRadius: 6,
                      background: accent,
                    }}
                  />
                </div>

                <div style={{ display: "flex", flexDirection: "column", gap: 10, flex: 1 }}>
                  {label ? (
                    <div
                      style={{
                        fontSize: 28,
                        fontWeight: 800,
                        lineHeight: 1.25,
                        color: WB.textPrimary,
                      }}
                    >
                      {label}
                    </div>
                  ) : null}
                  <div
                    style={{
                      fontSize: label ? 23 : 26,
                      fontWeight: 600,
                      lineHeight: 1.42,
                      color: label ? WB.textSecondary : WB.textPrimary,
                    }}
                  >
                    {body}
                  </div>
                </div>

                {/* Mini Processor / Node Footer Strip */}
                <div style={{ display: "flex", gap: 6 }}>
                  {[0, 1, 2, 3].map((pin) => (
                    <div
                      key={pin}
                      style={{
                        height: 5,
                        flex: 1,
                        borderRadius: 3,
                        background: pin <= idx ? accent : WB.borderSubtle,
                      }}
                    />
                  ))}
                </div>
              </div>

              {/* Animated Connector Pipe with Traveling Amber Dot */}
              {!isLast ? (
                <div
                  style={{
                    width: 48,
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "center",
                    position: "relative",
                    flexShrink: 0,
                  }}
                >
                  <div
                    style={{
                      width: "100%",
                      height: 3,
                      background: WB.border,
                      position: "relative",
                      overflow: "hidden",
                    }}
                  >
                    <div
                      style={{
                        position: "absolute",
                        top: -4,
                        left: `${packetProgress * 100}%`,
                        width: 11,
                        height: 11,
                        borderRadius: 6,
                        background: WB.amber,
                        transform: "translateX(-50%)",
                      }}
                    />
                  </div>
                </div>
              ) : null}
            </React.Fragment>
          );
        })}
      </div>
    </div>
  );
};

/**
 * 4. METRIC & DATA-FLOW IMPACT CARD (Frame 5 style)
 * Highlights real-world metrics/numbers alongside an animated amber packet stream into a server rack.
 */
export const MetricFlowScene: React.FC<SceneProps> = ({ slide, slideIndex }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const bullets = slide.bullets.slice(0, 4);

  const flowEnter = spring({ frame: frame - 5, fps, config: { damping: 18, stiffness: 110 } });
  const dotPhase = (frame * 0.04) % 1;

  return (
    <div
      style={{
        display: "flex",
        flexDirection: "column",
        justifyContent: "center",
        gap: 30,
        height: "100%",
      }}
    >
      <SceneHeading heading={slide.heading} slideIndex={slideIndex} />

      <div style={{ display: "flex", gap: 36, alignItems: "stretch", flex: 1, maxHeight: 540 }}>
        {/* Left: Metric / Proof Cards */}
        <div
          style={{
            flex: 1.25,
            display: "flex",
            flexDirection: "column",
            justifyContent: "center",
            gap: 18,
          }}
        >
          {bullets.map((bullet, idx) => {
            const p = spring({
              frame: frame - (6 + idx * 8),
              fps,
              config: { damping: 18, stiffness: 120 },
            });
            const metric = extractPrimaryMetric(bullet);
            const { label, body } = splitLabelBody(bullet);

            return (
              <div
                key={idx}
                style={{
                  background: WB.surface,
                  border: `1.5px solid ${metric ? WB.amber : WB.border}`,
                  borderRadius: 18,
                  padding: "20px 26px",
                  display: "flex",
                  alignItems: "center",
                  gap: 22,
                  opacity: p,
                  transform: `translateX(${(1 - p) * 26}px)`,
                }}
              >
                <div
                  style={{
                    minWidth: 112,
                    padding: "10px 16px",
                    borderRadius: 12,
                    background: metric ? WB.amberSoft : WB.surfaceElevated,
                    border: `1.5px solid ${metric ? WB.amber : WB.border}`,
                    color: metric ? WB.amber : WB.slateBlue,
                    fontFamily: MONO_FONT,
                    fontSize: metric ? 26 : 22,
                    fontWeight: 900,
                    textAlign: "center",
                    flexShrink: 0,
                  }}
                >
                  {metric || `#${String(idx + 1).padStart(2, "0")}`}
                </div>

                <div style={{ fontSize: 25, fontWeight: 600, lineHeight: 1.38, color: WB.textSecondary }}>
                  {label ? (
                    <>
                      <span style={{ color: WB.textPrimary, fontWeight: 800 }}>{label}: </span>
                      {body}
                    </>
                  ) : (
                    body
                  )}
                </div>
              </div>
            );
          })}
        </div>

        {/* Right: Animated Data Stream -> Server Rack Visual (Frame 5 motif) */}
        <div
          style={{
            flex: 0.75,
            background: WB.surface,
            border: `1.5px solid ${WB.border}`,
            borderRadius: 22,
            padding: "32px 28px",
            display: "flex",
            flexDirection: "column",
            alignItems: "center",
            justifyContent: "center",
            gap: 28,
            opacity: flowEnter,
            transform: `scale(${0.95 + flowEnter * 0.05})`,
          }}
        >
          {/* Animated Packet Stream SVG */}
          <svg width="460" height="290" viewBox="0 0 460 290">
            {/* Source Node */}
            <rect
              x="16"
              y="98"
              width="86"
              height="86"
              rx="18"
              fill={WB.surfaceElevated}
              stroke={WB.terracotta}
              strokeWidth="3"
            />
            <circle cx="59" cy="141" r="18" fill={WB.terracottaSoft} stroke={WB.terracotta} strokeWidth="2.5" />
            <circle cx="59" cy="141" r="6" fill={WB.terracotta} />

            {/* Horizontal Flow Pipe */}
            <line x1="102" y1="141" x2="294" y2="141" stroke={WB.border} strokeWidth="3" />

            {/* Flowing Warm Amber Data Dots (Frame 5 signature!) */}
            {[0, 1, 2, 3, 4, 5].map((i) => {
              const t = (dotPhase + i / 6) % 1;
              const cx = 114 + t * 170;
              return <circle key={i} cx={cx} cy="141" r="8" fill={WB.amber} />;
            })}

            {/* Multi-tier Server Rack */}
            <rect
              x="296"
              y="32"
              width="146"
              height="226"
              rx="18"
              fill={WB.surfaceElevated}
              stroke={WB.border}
              strokeWidth="3"
            />
            {[0, 1, 2].map((tier) => {
              const y = 52 + tier * 62;
              const activeBlink = Math.floor(frame / 15 + tier) % 2 === 0;
              return (
                <g key={tier}>
                  <rect
                    x="312"
                    y={y}
                    width="114"
                    height="46"
                    rx="10"
                    fill={WB.canvasBg}
                    stroke={WB.borderSubtle}
                    strokeWidth="2"
                  />
                  <line x1="326" y1={y + 18} x2="368" y2={y + 18} stroke={WB.textMuted} strokeWidth="3" strokeLinecap="round" />
                  <line x1="326" y1={y + 30} x2="356" y2={y + 30} stroke={WB.border} strokeWidth="3" strokeLinecap="round" />
                  <circle cx="394" cy={y + 23} r="5" fill={WB.sage} />
                  <circle cx="410" cy={y + 23} r="5" fill={activeBlink ? WB.amber : WB.border} />
                </g>
              );
            })}
          </svg>

          <div
            style={{
              fontFamily: MONO_FONT,
              fontSize: 18,
              fontWeight: 700,
              letterSpacing: 1.5,
              color: WB.textMuted,
              textTransform: "uppercase",
            }}
          >
            REAL-WORLD THROUGHPUT & EFFICIENCY
          </div>
        </div>
      </div>
    </div>
  );
};

/**
 * 5. ANNOTATED CODE / TERMINAL WINDOW (Frame 7 style)
 * Dark terminal frame with semantic syntax coloring & animated amber callout highlight boxes.
 */
export const CodeTerminalScene: React.FC<SceneProps> = ({ slide, slideIndex }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();

  const rawCode = (slide.codeSnippet || "").trim();
  const codeLines = rawCode.split("\n").slice(0, 14);
  const bullets = slide.bullets.slice(0, 4);

  const hasError = /\b(error|panic|fail|exception|err\[)\b/i.test(rawCode);
  const hasHelp = /\b(help:|note:|ok|pass|\+\+\+)\b/i.test(rawCode);
  const borderColor = hasError ? WB.coral : hasHelp ? WB.sage : WB.border;

  const terminalEnter = spring({ frame: frame - 4, fps, config: { damping: 20, stiffness: 115 } });

  return (
    <div
      style={{
        display: "flex",
        flexDirection: "column",
        justifyContent: "center",
        gap: 26,
        height: "100%",
      }}
    >
      <SceneHeading heading={slide.heading} slideIndex={slideIndex} />

      <div style={{ display: "flex", gap: 30, alignItems: "stretch", flex: 1, maxHeight: 560 }}>
        {/* Left: Compact Bullet Context (if bullets exist) */}
        {bullets.length > 0 ? (
          <div
            style={{
              flex: 0.78,
              background: WB.surface,
              border: `1.5px solid ${WB.border}`,
              borderRadius: 20,
              padding: "28px 30px",
              display: "flex",
              flexDirection: "column",
              justifyContent: "center",
              gap: 18,
            }}
          >
            {bullets.map((bullet, idx) => {
              const p = spring({
                frame: frame - (6 + idx * 7),
                fps,
                config: { damping: 18, stiffness: 120 },
              });
              const { label, body } = splitLabelBody(bullet);
              return (
                <div
                  key={idx}
                  style={{
                    display: "flex",
                    alignItems: "flex-start",
                    gap: 14,
                    opacity: p,
                    transform: `translateX(${(1 - p) * 20}px)`,
                  }}
                >
                  <div
                    style={{
                      width: 10,
                      height: 10,
                      borderRadius: 5,
                      marginTop: 11,
                      background: WB.amber,
                      flexShrink: 0,
                    }}
                  />
                  <div style={{ fontSize: 24, fontWeight: 600, lineHeight: 1.4, color: WB.textSecondary }}>
                    {label ? (
                      <>
                        <span style={{ color: WB.textPrimary, fontWeight: 800 }}>{label}: </span>
                        {body}
                      </>
                    ) : (
                      body
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        ) : null}

        {/* Right (or Full): Annotated Terminal / Compiler Window */}
        <div
          style={{
            flex: 1.22,
            background: WB.terminalBg,
            border: `2px solid ${borderColor}`,
            borderRadius: 20,
            padding: "24px 30px",
            display: "flex",
            flexDirection: "column",
            gap: 16,
            boxShadow: "0 22px 54px rgba(0, 0, 0, 0.55)",
            opacity: terminalEnter,
            transform: `translateY(${(1 - terminalEnter) * 20}px)`,
            overflow: "hidden",
          }}
        >
          {/* Minimal Terminal Header */}
          <div
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              paddingBottom: 12,
              borderBottom: `1px solid ${WB.borderSubtle}`,
            }}
          >
            <div style={{ display: "flex", alignItems: "center", gap: 9 }}>
              <div style={{ width: 12, height: 12, borderRadius: 6, background: WB.coral }} />
              <div style={{ width: 12, height: 12, borderRadius: 6, background: WB.amber }} />
              <div style={{ width: 12, height: 12, borderRadius: 6, background: WB.sage }} />
            </div>
            <span
              style={{
                fontFamily: MONO_FONT,
                fontSize: 16,
                fontWeight: 700,
                letterSpacing: 1.5,
                color: WB.textMuted,
              }}
            >
              {hasError ? "COMPILER DIAGNOSTICS" : "CODE / TERMINAL"}
            </span>
          </div>

          {/* Syntax-Colored Lines + Amber Callout Highlight Boxes (Frame 7 signature!) */}
          <div
            style={{
              display: "flex",
              flexDirection: "column",
              gap: 6,
              fontFamily: MONO_FONT,
              fontSize: codeLines.length > 10 ? 20 : 22,
              lineHeight: 1.48,
            }}
          >
            {codeLines.map((line, idx) => {
              const trimmed = line.trim();
              const isErrorLine = /^(error|panic|fatal|\^\^)/i.test(trimmed);
              const isNoteLine = /^(note:|-->|warning:)/i.test(trimmed);
              const isHelpLine = /^(help:|\+\+\+|\/\/\s*fix)/i.test(trimmed);
              const isComment = /^(\/\/|#|--)/.test(trimmed);

              // Highlight key diagnostic or core code line with Frame 7 amber box
              const shouldAmberBox =
                isNoteLine ||
                (codeLines.length >= 4 && !hasError && idx === Math.floor(codeLines.length / 2));

              const lineColor = isErrorLine
                ? WB.coral
                : isHelpLine
                  ? WB.sage
                  : isNoteLine
                    ? WB.slateBlue
                    : isComment
                      ? WB.textMuted
                      : WB.textPrimary;

              const boxReveal = spring({
                frame: frame - (14 + idx * 3),
                fps,
                config: { damping: 18, stiffness: 140 },
              });

              return (
                <div
                  key={idx}
                  style={{
                    display: "flex",
                    alignItems: "center",
                    gap: 16,
                    padding: shouldAmberBox ? "4px 12px" : "2px 6px",
                    borderRadius: 10,
                    border: shouldAmberBox
                      ? `2px solid rgba(245, 192, 79, ${boxReveal})`
                      : "2px solid transparent",
                    background: shouldAmberBox
                      ? `rgba(245, 192, 79, ${0.09 * boxReveal})`
                      : "transparent",
                  }}
                >
                  <span
                    style={{
                      width: 28,
                      textAlign: "right",
                      color: WB.textMuted,
                      opacity: 0.55,
                      userSelect: "none",
                      flexShrink: 0,
                      fontSize: 17,
                    }}
                  >
                    {idx + 1}
                  </span>
                  <span
                    style={{
                      color: lineColor,
                      whiteSpace: "pre-wrap",
                      wordBreak: "break-word",
                    }}
                  >
                    {line || " "}
                  </span>
                </div>
              );
            })}
          </div>
        </div>
      </div>
    </div>
  );
};

/**
 * 6. SYNTHESIS & VERIFIED OUTRO (Frame 8 style)
 * Modular memory/concept slots (with active amber block) + sage-green verified badge card.
 */
export const OutroSynthesisScene: React.FC<SceneProps> = ({ slide, slideIndex }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const bullets = slide.bullets.slice(0, 4);

  const cardEnter = spring({ frame: frame - 4, fps, config: { damping: 18, stiffness: 115 } });
  const checkPop = spring({ frame: frame - 12, fps, config: { damping: 14, stiffness: 150 } });
  const activeSlot = Math.floor(frame / 24) % 6;

  return (
    <div
      style={{
        display: "flex",
        flexDirection: "column",
        alignItems: "center",
        justifyContent: "center",
        gap: 32,
        height: "100%",
      }}
    >
      <SceneHeading
        heading={slide.heading}
        slideIndex={slideIndex}
        center
      />

      {/* Sage-Green Verified Synthesis Card (Frame 8 motif) */}
      <div
        style={{
          position: "relative",
          width: 1260,
          background: WB.surface,
          border: `2.5px solid ${WB.sage}`,
          borderRadius: 24,
          padding: "36px 46px",
          display: "flex",
          flexDirection: "column",
          gap: 20,
          boxShadow: "0 24px 60px rgba(0, 0, 0, 0.5)",
          opacity: cardEnter,
          transform: `translateY(${(1 - cardEnter) * 22}px)`,
        }}
      >
        {/* Top-Right Sage Checkmark Circle */}
        <div
          style={{
            position: "absolute",
            top: -26,
            right: -22,
            width: 64,
            height: 64,
            borderRadius: 32,
            background: WB.canvasBg,
            border: `3px solid ${WB.sage}`,
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
            transform: `scale(${checkPop})`,
          }}
        >
          <svg width="30" height="30" viewBox="0 0 24 24" fill="none">
            <path
              d="M5 13l4 4L19 7"
              stroke={WB.sage}
              strokeWidth="3.2"
              strokeLinecap="round"
              strokeLinejoin="round"
            />
          </svg>
        </div>

        {bullets.map((bullet, idx) => {
          const p = spring({
            frame: frame - (8 + idx * 8),
            fps,
            config: { damping: 18, stiffness: 120 },
          });
          const { label, body } = splitLabelBody(bullet);
          return (
            <div
              key={idx}
              style={{
                display: "flex",
                alignItems: "flex-start",
                gap: 18,
                opacity: p,
                transform: `translateX(${(1 - p) * 20}px)`,
              }}
            >
              <div
                style={{
                  width: 12,
                  height: 12,
                  borderRadius: 6,
                  marginTop: 13,
                  background: WB.sage,
                  flexShrink: 0,
                }}
              />
              <div style={{ fontSize: 28, fontWeight: 700, lineHeight: 1.4, color: WB.textSecondary }}>
                {label ? (
                  <>
                    <span style={{ color: WB.textPrimary, fontWeight: 900 }}>{label}: </span>
                    {body}
                  </>
                ) : (
                  body
                )}
              </div>
            </div>
          );
        })}
      </div>

      {/* Modular Slot Strip (Frame 8 bottom-left memory-block motif) */}
      <div style={{ display: "flex", alignItems: "center", gap: 14 }}>
        {[0, 1, 2, 3, 4, 5].map((slot) => {
          const isActive = slot === activeSlot;
          return (
            <div
              key={slot}
              style={{
                width: 68,
                height: 46,
                borderRadius: 12,
                background: isActive ? WB.amberSoft : WB.surface,
                border: `2px solid ${isActive ? WB.amber : WB.border}`,
              }}
            />
          );
        })}
      </div>
    </div>
  );
};
