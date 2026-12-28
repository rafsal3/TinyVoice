import type { OverlayStyle } from "../types";

export interface OverlayMeta {
  id: OverlayStyle;
  num: string;
  name: string;
  width: number;
  height: number;
  hasLiveText: boolean;
}

export const OVERLAY_CATALOG: OverlayMeta[] = [
  { id: "mono_titanium_pill", num: "01", name: "Mono Titanium Pill", width: 248, height: 68, hasLiveText: false },
  { id: "frosted_glass_pill", num: "02", name: "Frosted Glass Pill", width: 248, height: 68, hasLiveText: false },
  { id: "live_bars_capsule", num: "03", name: "Live Bars Capsule", width: 240, height: 68, hasLiveText: false },
  { id: "porcelain_light", num: "04", name: "Porcelain Light", width: 248, height: 68, hasLiveText: false },
  { id: "titanium_orb", num: "05", name: "Titanium Orb", width: 112, height: 112, hasLiveText: false },
  { id: "radar_ripple", num: "06", name: "Radar Ripple", width: 120, height: 132, hasLiveText: false },
  { id: "micro_corner_chip", num: "07", name: "Micro Corner Chip", width: 168, height: 54, hasLiveText: false },
  { id: "progress_ring_dial", num: "08", name: "Progress Ring Dial", width: 108, height: 108, hasLiveText: false },
  { id: "dynamic_island", num: "09", name: "Dynamic Island", width: 254, height: 68, hasLiveText: false },
  { id: "island_live_text", num: "10", name: "Island Live Text", width: 380, height: 86, hasLiveText: true },
  { id: "top_edge_ribbon", num: "11", name: "Top Edge Ribbon", width: 410, height: 56, hasLiveText: true },
  { id: "floating_dock_bar", num: "12", name: "Floating Dock Bar", width: 320, height: 72, hasLiveText: false },
  { id: "live_subtitle_card", num: "13", name: "Live Subtitle Card", width: 380, height: 116, hasLiveText: true },
  { id: "glass_speech_bubble", num: "14", name: "Glass Speech Bubble", width: 368, height: 122, hasLiveText: true },
  { id: "split_action_card", num: "15", name: "Split Action Card", width: 376, height: 114, hasLiveText: true },
  { id: "terminal_box", num: "16", name: "Terminal Box", width: 376, height: 100, hasLiveText: true },
  { id: "braun_hardware", num: "17", name: "Braun Hardware", width: 256, height: 70, hasLiveText: false },
  { id: "aurora_glow_bar", num: "18", name: "Aurora Glow Bar", width: 288, height: 72, hasLiveText: false },
  { id: "vertical_side_rail", num: "19", name: "Vertical Side Rail", width: 82, height: 214, hasLiveText: false },
  { id: "dual_tone_split_pill", num: "20", name: "Dual-Tone Split Pill", width: 254, height: 68, hasLiveText: false },
];

export function getOverlayMeta(style: OverlayStyle): OverlayMeta {
  return (
    OVERLAY_CATALOG.find((o) => o.id === style) ?? OVERLAY_CATALOG[0]
  );
}
