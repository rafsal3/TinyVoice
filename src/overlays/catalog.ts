import type { OverlayStyle } from "../types";

export interface OverlayMeta {
  id: OverlayStyle;
  num: string;
  name: string;
  width: number;
  height: number;
  hasLiveText: boolean;
}

/**
 * Transparent padding reserved around every overlay card so outer shadows
 * and subtle glows never touch the window edge (>= offset + blur * 1.5 + 8px).
 */
export const OVERLAY_PAD_X = 26;
export const OVERLAY_PAD_Y = 26;
export const OVERLAY_MAX_WIDTH = 560;
export const OVERLAY_MAX_HEIGHT = 420;

export const OVERLAY_CATALOG: OverlayMeta[] = [
  { id: "mono_titanium_pill", num: "01", name: "Mono Titanium Pill", width: 268, height: 96, hasLiveText: false },
  { id: "frosted_glass_pill", num: "02", name: "Frosted Glass Pill", width: 272, height: 96, hasLiveText: false },
  { id: "live_bars_capsule", num: "03", name: "Live Bars Capsule", width: 272, height: 98, hasLiveText: false },
  { id: "porcelain_light", num: "04", name: "Porcelain Light", width: 268, height: 96, hasLiveText: false },
  { id: "titanium_orb", num: "05", name: "Titanium Orb", width: 140, height: 140, hasLiveText: false },
  { id: "radar_ripple", num: "06", name: "Radar Ripple", width: 136, height: 156, hasLiveText: false },
  { id: "micro_corner_chip", num: "07", name: "Micro Corner Chip", width: 196, height: 84, hasLiveText: false },
  { id: "progress_ring_dial", num: "08", name: "Progress Ring Dial", width: 128, height: 128, hasLiveText: false },
  { id: "dynamic_island", num: "09", name: "Dynamic Island", width: 272, height: 96, hasLiveText: false },
  { id: "island_live_text", num: "10", name: "Island Live Text", width: 400, height: 108, hasLiveText: true },
  { id: "top_edge_ribbon", num: "11", name: "Top Edge Ribbon", width: 430, height: 96, hasLiveText: true },
  { id: "floating_dock_bar", num: "12", name: "Floating Dock Bar", width: 332, height: 98, hasLiveText: false },
  { id: "live_subtitle_card", num: "13", name: "Live Subtitle Card", width: 400, height: 136, hasLiveText: true },
  { id: "glass_speech_bubble", num: "14", name: "Glass Speech Bubble", width: 388, height: 156, hasLiveText: true },
  { id: "split_action_card", num: "15", name: "Split Action Card", width: 396, height: 140, hasLiveText: true },
  { id: "terminal_box", num: "16", name: "Terminal Box", width: 396, height: 124, hasLiveText: true },
  { id: "braun_hardware", num: "17", name: "Braun Hardware", width: 268, height: 98, hasLiveText: false },
  { id: "aurora_glow_bar", num: "18", name: "Aurora Glow Bar", width: 308, height: 102, hasLiveText: false },
  { id: "vertical_side_rail", num: "19", name: "Vertical Side Rail", width: 108, height: 228, hasLiveText: false },
  { id: "dual_tone_split_pill", num: "20", name: "Dual-Tone Split Pill", width: 268, height: 96, hasLiveText: false },
];

export function getOverlayMeta(style: OverlayStyle): OverlayMeta {
  return OVERLAY_CATALOG.find((o) => o.id === style) ?? OVERLAY_CATALOG[0];
}
