import React from "react";
import { colorA, colorB, nameA, nameB } from "../theme";

export const VersusBar: React.FC<{ opacityA: number; opacityB: number }> = ({ opacityA, opacityB }) => (
  <div style={{ position: "absolute", top: 108, left: 100, right: 100, height: 78, display: "flex", alignItems: "center" }}>
    <div style={{ flex: 1, textAlign: "center", whiteSpace: "nowrap", fontSize: 46, fontWeight: 900, color: colorA, opacity: opacityA }}>{nameA}</div>
    <div style={{ width: 64, height: 64, flexShrink: 0, borderRadius: 32, background: "#ffffff14", display: "flex", alignItems: "center", justifyContent: "center", fontSize: 26, fontWeight: 900 }}>VS</div>
    <div style={{ flex: 1, textAlign: "center", whiteSpace: "nowrap", fontSize: 46, fontWeight: 900, color: colorB, opacity: opacityB }}>{nameB}</div>
  </div>
);
