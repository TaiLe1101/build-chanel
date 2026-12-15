import React from "react";

export const BrandHeader: React.FC<{ channelName: string }> = ({ channelName }) => (
  <div style={{ position: "absolute", top: 32, left: "50%", transform: "translateX(-50%)", whiteSpace: "nowrap", border: "2px solid #ffffff30", borderRadius: 50, padding: "10px 28px", fontSize: 26, fontWeight: 900, letterSpacing: 4 }}>
    ⚡ {channelName}
  </div>
);
