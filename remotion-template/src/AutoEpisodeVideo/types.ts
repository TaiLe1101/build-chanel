import { z } from "zod";

export const slideSchema = z.object({
  heading: z.string(),
  bullets: z.array(z.string()).default([]),
  codeSnippet: z.string().nullable().optional(),
  startSecs: z.number().nonnegative().optional(),
  endSecs: z.number().nonnegative().optional(),
});

export const subtitleCueSchema = z.object({
  startSecs: z.number().nonnegative(),
  endSecs: z.number().nonnegative(),
  text: z.string(),
});

export const autoEpisodeVideoSchema = z.object({
  channelName: z.string().default("AUTO YOUTUBE STUDIO"),
  episodeIndex: z.number().int().positive().default(1),
  title: z.string().default("Auto YouTube Episode"),
  description: z.string().default(""),
  audioPath: z.string().default(""),
  durationInSecs: z.number().positive().default(12),
  narrationScript: z.string().default(""),
  slides: z.array(slideSchema).default([]),
  subtitles: z.array(subtitleCueSchema).optional(),
});

export const episodeThumbnailSchema = z.object({
  title: z.string().default("Auto YouTube Episode"),
  highlightTags: z.array(z.string()).default([]),
  codeSnippet: z.string().nullable().optional(),
  episodeIndex: z.number().int().positive().default(1),
});

export type SlideItem = z.infer<typeof slideSchema>;
export type SubtitleCue = z.infer<typeof subtitleCueSchema>;
export type AutoEpisodeVideoProps = z.infer<typeof autoEpisodeVideoSchema>;
export type EpisodeThumbnailProps = z.infer<typeof episodeThumbnailSchema>;
