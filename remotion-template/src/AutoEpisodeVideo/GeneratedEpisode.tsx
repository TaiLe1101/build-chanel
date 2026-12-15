import React from "react";
import { AutoEpisodeProps, AutoEpisodeVideo } from "./AutoEpisodeVideo";

export const GeneratedEpisode: React.FC<AutoEpisodeProps> = (props) => {
  return <AutoEpisodeVideo {...props} />;
};
