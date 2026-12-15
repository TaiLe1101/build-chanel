/**
 * Dark Engineering Whiteboard Design System
 * Modeled after the visual language of "Vì Sao Phần Mềm Nào Bây Giờ Cũng Được Viết Lại Bằng Rust?"
 * 16:9 YouTube Long-Form (1920x1080 @ 30fps)
 */
export const WB = {
  // Canvas & Blueprint Grid
  canvasBg: "#111318",
  gridLine: "rgba(255, 255, 255, 0.038)",
  gridSize: 64,

  // Elevated Surfaces & Borders
  surface: "#1B1F26",
  surfaceElevated: "#222730",
  terminalBg: "#161920",
  border: "#323946",
  borderSubtle: "#252B36",

  // Typography
  textPrimary: "#F8FAFC",
  textSecondary: "#CBD5E1",
  textMuted: "#94A3B8",

  // Semantic Engineering Accents
  amber: "#F5C04F",
  amberSoft: "rgba(245, 192, 79, 0.14)",
  terracotta: "#D97757",
  terracottaSoft: "rgba(217, 119, 87, 0.16)",
  coral: "#F06464",
  coralSoft: "rgba(240, 100, 100, 0.14)",
  sage: "#84CC7A",
  sageSoft: "rgba(132, 204, 122, 0.14)",
  slateBlue: "#7EB6C9",
  slateBlueSoft: "rgba(126, 182, 201, 0.14)",

  // Cohesive Icon Tile Accents (Hook Ecosystem Checklist)
  iconTiles: [
    { bg: "#D9F99D", fg: "#111318" }, // Lime-yellow
    { bg: "#C084FC", fg: "#111318" }, // Soft purple
    { bg: "#7EB6C9", fg: "#111318" }, // Slate blue
    { bg: "#F5C04F", fg: "#111318" }, // Warm amber
    { bg: "#D97757", fg: "#111318" }, // Terracotta
    { bg: "#84CC7A", fg: "#111318" }, // Sage green
  ],
} as const;

export const MONO_FONT = '"Cascadia Code", "Consolas", "Fira Code", monospace';
