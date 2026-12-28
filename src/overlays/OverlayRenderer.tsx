import { useEffect, useRef } from "react";
import type { OverlayStyle } from "../types";
import { getOverlayMeta } from "./catalog";

export type OverlayMode =
  | "idle"
  | "loading"
  | "recording"
  | "processing"
  | "done"
  | "canceled"
  | "error";

export interface OverlayRenderProps {
  style: OverlayStyle;
  mode: OverlayMode;
  label: string;
  elapsed: number;
  level: number; // 0..1 live mic level
  committed: string;
  tentative: string;
  language: string;
  secondaryLanguage?: string | null;
  showText?: boolean;
  preview?: boolean;
  onStop?: () => void;
  onCancel?: () => void;
}

function fmt(secs: number): string {
  const m = Math.floor(secs / 60);
  const s = secs % 60;
  return `${m}:${String(s).padStart(2, "0")}`;
}

function fmtPad(secs: number): string {
  const m = Math.floor(secs / 60);
  const s = secs % 60;
  return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
}

function WaveBars({
  base,
  level,
  mode,
  color,
  w = 3,
  gap = 2.5,
  radius = 2,
}: {
  base: number[];
  level: number;
  mode: OverlayMode;
  color: string;
  w?: number;
  gap?: number;
  radius?: number;
}) {
  const activeBoost =
    mode === "recording"
      ? Math.max(0.35, Math.min(1, 0.35 + level * 1.15))
      : mode === "processing"
        ? 0.48
        : 0.28;
  return (
    <span
      className="inline-flex shrink-0 items-center"
      style={{ gap: `${gap}px`, height: `${Math.max(...base)}px` }}
    >
      {base.map((maxH, i) => {
        const wave =
          mode === "recording"
            ? 0.72 + 0.28 * Math.sin(i * 1.4 + level * 12)
            : 0.65;
        const h = Math.max(4, Math.round(maxH * activeBoost * wave));
        return (
          <span
            key={i}
            className="inline-block transition-[height] duration-75"
            style={{
              width: `${w}px`,
              height: `${h}px`,
              borderRadius: `${radius}px`,
              background: color,
            }}
          />
        );
      })}
    </span>
  );
}

function Grip({ color = "rgba(255,255,255,0.34)" }: { color?: string }) {
  return (
    <span
      className="grid shrink-0 grid-cols-2 gap-[2.5px]"
      aria-hidden="true"
    >
      {Array.from({ length: 6 }).map((_, i) => (
        <span
          key={i}
          className="block h-[2.5px] w-[2.5px] rounded-full"
          style={{ background: color }}
        />
      ))}
    </span>
  );
}

function StatusDot({
  mode,
  light = false,
}: {
  mode: OverlayMode;
  light?: boolean;
}) {
  const cls =
    mode === "recording"
      ? "bg-red-500 animate-pulse shadow-[0_0_6px_rgba(239,68,68,0.75)]"
      : mode === "processing"
        ? "border-2 border-sky-400 border-t-transparent animate-spin bg-transparent"
        : mode === "loading"
          ? "bg-amber-400 animate-pulse"
          : mode === "done"
            ? "bg-emerald-500"
            : mode === "error"
              ? "bg-rose-500"
              : light
                ? "bg-zinc-500"
                : "bg-zinc-400";
  return <span className={`block h-2.5 w-2.5 shrink-0 rounded-full ${cls}`} />;
}

function LiveScrollText({
  committed,
  tentative,
  mode,
  label,
  preview,
  light = false,
  className = "",
  prefix,
  suffix,
}: {
  committed: string;
  tentative: string;
  mode: OverlayMode;
  label: string;
  preview: boolean;
  light?: boolean;
  className?: string;
  prefix?: React.ReactNode;
  suffix?: React.ReactNode;
}) {
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const hasLive = committed.trim().length > 0 || tentative.trim().length > 0;

  useEffect(() => {
    const el = scrollRef.current;
    if (!el) return;
    el.scrollTop = el.scrollHeight;
  }, [committed, tentative, mode]);

  return (
    <div
      ref={scrollRef}
      tabIndex={-1}
      className={`tv-overlay-scroll ${light ? "tv-overlay-scroll-light" : ""} min-w-0 whitespace-pre-wrap break-words leading-relaxed ${
        preview ? "max-h-[4.2em] overflow-hidden" : "max-h-[280px] overflow-y-auto"
      } ${className}`}
    >
      {prefix}
      {hasLive ? (
        <>
          <span>{committed}</span>
          <span className={light ? "text-zinc-500" : "text-zinc-400"}>
            {tentative}
          </span>
        </>
      ) : (
        <span className={light ? "text-zinc-500" : "text-zinc-400"}>
          {mode === "loading"
            ? "Loading model…"
            : mode === "processing"
              ? "Processing…"
              : mode === "done"
                ? label
                : mode === "canceled"
                  ? "Canceled"
                  : mode === "error"
                    ? label
                    : preview
                      ? "Live speech appears here…"
                      : "Listening…"}
        </span>
      )}
      {suffix}
    </div>
  );
}

function shortBadge(mode: OverlayMode): string {
  switch (mode) {
    case "recording":
      return "REC";
    case "processing":
      return "PROC";
    case "loading":
      return "LOAD";
    case "canceled":
      return "STOP";
    case "error":
      return "ERR";
    case "done":
      return "OK";
    default:
      return "RDY";
  }
}

export default function OverlayRenderer({
  style,
  mode,
  label,
  elapsed,
  level,
  committed,
  tentative,
  language,
  secondaryLanguage,
  showText = true,
  preview = false,
  onStop,
  onCancel,
}: OverlayRenderProps) {
  const primaryLang = (language || "en").toUpperCase();
  const secLang = secondaryLanguage ? secondaryLanguage.toUpperCase() : null;
  const lang =
    secLang && secLang !== primaryLang
      ? `${primaryLang}+${secLang}`
      : primaryLang;
  const hasLive = committed.trim().length > 0 || tentative.trim().length > 0;
  const meta = getOverlayMeta(style);
  const statusText =
    mode === "recording"
      ? "Recording"
      : mode === "processing"
        ? "Processing…"
        : mode === "loading"
          ? "Loading…"
          : label;

  const stopAction = (e: React.MouseEvent) => {
    e.stopPropagation();
    onStop?.();
  };
  const cancelAction = (e: React.MouseEvent) => {
    e.stopPropagation();
    onCancel?.();
  };

  const actionButtonsAllowed =
    !preview && (mode === "recording" || mode === "loading");

  const renderCard = () => {
    switch (style) {
      case "frosted_glass_pill":
        return (
          <div className="flex items-center gap-3 whitespace-nowrap rounded-full border border-white/22 bg-[#141720]/82 px-4 py-2.5 text-zinc-50 ring-1 ring-black/25 shadow-[0_2px_8px_rgba(0,0,0,0.22),inset_0_1px_0_rgba(255,255,255,0.28)] backdrop-blur-xl">
            <StatusDot mode={mode} />
            <WaveBars
              base={[7, 15, 22, 13, 19, 10]}
              level={level}
              mode={mode}
              color="#f8fafc"
            />
            <span className="font-mono text-xs font-medium tabular-nums text-zinc-100">
              {mode === "recording" ? fmt(elapsed) : statusText}
            </span>
          </div>
        );

      case "live_bars_capsule":
        return (
          <div className="flex items-center gap-3.5 whitespace-nowrap rounded-full border border-white/16 bg-[#0c0d10]/96 px-4 py-2.5 text-zinc-100 ring-1 ring-black/15 shadow-[0_2px_8px_rgba(0,0,0,0.22)]">
            <WaveBars
              base={[6, 12, 22, 26, 18, 12, 6]}
              level={level}
              mode={mode}
              color="linear-gradient(180deg,#ffffff,#71717a)"
              w={4}
              gap={3.5}
            />
            <span className="font-mono text-xs tabular-nums text-zinc-200">
              {mode === "recording" ? fmt(elapsed) : statusText}
            </span>
            {actionButtonsAllowed ? (
              <button
                type="button"
                data-overlay-interactive="true"
                onClick={cancelAction}
                className="flex h-5 w-5 cursor-pointer items-center justify-center rounded-full bg-white/12 text-[10px] text-zinc-200 hover:bg-white/22"
                title="Cancel"
              >
                ✕
              </button>
            ) : (
              <span className="flex h-5 w-5 items-center justify-center rounded-full bg-white/10 text-[10px] text-zinc-400">
                ✕
              </span>
            )}
          </div>
        );

      case "porcelain_light":
        return (
          <div className="flex items-center gap-2.5 whitespace-nowrap rounded-full border border-zinc-300 bg-[#fafafc]/98 px-4 py-2.5 text-[#111214] ring-1 ring-black/[0.06] shadow-[0_2px_8px_rgba(0,0,0,0.14)]">
            <Grip color="rgba(0,0,0,0.34)" />
            <StatusDot mode={mode} light />
            <span className="text-[13px] font-bold tracking-tight">
              {statusText}
            </span>
            {mode === "recording" && (
              <span className="font-mono text-xs tabular-nums text-zinc-600">
                {fmt(elapsed)}
              </span>
            )}
          </div>
        );

      case "titanium_orb": {
        const dotCls =
          mode === "recording"
            ? "bg-red-500 shadow-[0_0_6px_rgba(239,68,68,0.75)]"
            : mode === "processing"
              ? "bg-sky-400"
              : mode === "loading"
                ? "bg-amber-400"
                : mode === "done"
                  ? "bg-emerald-500"
                  : mode === "error"
                    ? "bg-rose-500"
                    : "bg-zinc-400";
        return (
          <div className="relative flex h-[86px] w-[86px] items-center justify-center">
            <div
              className={`absolute inset-1 rounded-full border-2 ${
                mode === "recording"
                  ? "animate-pulse border-red-500/55 shadow-[0_0_10px_rgba(239,68,68,0.35)]"
                  : mode === "processing"
                    ? "border-sky-400/60"
                    : mode === "done"
                      ? "border-emerald-400/60"
                      : "border-zinc-500/40"
              }`}
            />
            <button
              type="button"
              data-overlay-interactive="true"
              onClick={actionButtonsAllowed ? stopAction : undefined}
              className={`flex h-[62px] w-[62px] items-center justify-center rounded-full border border-white/20 bg-[radial-gradient(circle_at_35%_30%,#27282e,#0b0c0e)] ring-1 ring-black/20 shadow-[0_2px_8px_rgba(0,0,0,0.28)] ${
                actionButtonsAllowed ? "cursor-pointer" : "cursor-grab"
              }`}
              title={actionButtonsAllowed ? "Stop & Paste" : undefined}
            >
              <WaveBars
                base={[8, 17, 26, 17, 8]}
                level={level}
                mode={mode}
                color="linear-gradient(180deg,#fff,#9ca3af)"
                w={3.5}
                gap={3}
              />
            </button>
            <span
              className={`absolute right-2.5 top-2.5 h-3 w-3 rounded-full border-2 border-[#0b0c0e] ${dotCls}`}
            />
          </div>
        );
      }

      case "radar_ripple":
        return (
          <div className="flex flex-col items-center gap-1.5">
            <div className="relative flex h-[76px] w-[76px] items-center justify-center">
              <span
                className={`absolute inset-1 rounded-full border-[1.5px] ${
                  mode === "recording"
                    ? "tv-radar-ping border-red-500/50"
                    : "border-zinc-500/30"
                }`}
              />
              <span
                className={`absolute inset-3.5 rounded-full border-[1.5px] ${
                  mode === "recording"
                    ? "border-red-500/55"
                    : mode === "processing"
                      ? "border-sky-400/50"
                      : mode === "done"
                        ? "border-emerald-400/50"
                        : "border-zinc-500/35"
                }`}
              />
              <button
                type="button"
                data-overlay-interactive="true"
                onClick={actionButtonsAllowed ? stopAction : undefined}
                className={`flex h-8 w-8 items-center justify-center rounded-full ring-1 ring-black/15 shadow-[0_0_10px_rgba(239,68,68,0.45)] ${
                  actionButtonsAllowed ? "cursor-pointer" : "cursor-grab"
                } ${
                  mode === "processing"
                    ? "bg-sky-500 shadow-[0_0_10px_rgba(56,189,248,0.45)]"
                    : mode === "done"
                      ? "bg-emerald-500 shadow-[0_0_10px_rgba(16,185,129,0.45)]"
                      : mode === "loading"
                        ? "bg-amber-500 shadow-[0_0_10px_rgba(245,158,11,0.45)]"
                        : "bg-red-500"
                }`}
                title={actionButtonsAllowed ? "Stop & Paste" : undefined}
              >
                <span className="block h-2.5 w-2.5 rounded-[2px] bg-white" />
              </button>
            </div>
            <span className="whitespace-nowrap rounded-full border border-white/15 bg-[#0f1014]/94 px-2 py-0.5 font-mono text-[11px] tabular-nums text-zinc-100 ring-1 ring-black/15 shadow-[0_2px_6px_rgba(0,0,0,0.20)]">
              {mode === "recording" ? fmt(elapsed) : statusText}
            </span>
          </div>
        );

      case "micro_corner_chip":
        return (
          <div className="flex items-center gap-2 whitespace-nowrap rounded-lg border border-red-500/55 bg-[#0f1014]/96 px-3 py-1.5 ring-1 ring-black/15 shadow-[0_2px_7px_rgba(0,0,0,0.20)]">
            <StatusDot mode={mode} />
            <span className="text-[11px] font-bold uppercase tracking-wider text-red-300">
              {mode === "recording" || mode === "processing" || mode === "loading"
                ? shortBadge(mode)
                : label.slice(0, 6)}
            </span>
            {mode === "recording" && (
              <span className="font-mono text-[11px] tabular-nums text-zinc-200">
                {fmt(elapsed)}
              </span>
            )}
          </div>
        );

      case "progress_ring_dial": {
        const stroke =
          mode === "recording"
            ? "#ef4444"
            : mode === "processing"
              ? "#38bdf8"
              : mode === "done"
                ? "#34d399"
                : mode === "error"
                  ? "#fb7185"
                  : "#f59e0b";
        return (
          <div className="relative flex h-[76px] w-[76px] items-center justify-center rounded-full border border-white/14 bg-[#111216] ring-1 ring-black/20 shadow-[0_2px_8px_rgba(0,0,0,0.22)]">
            <svg
              width="76"
              height="76"
              viewBox="0 0 76 76"
              className={`absolute inset-0 ${
                mode === "processing" || mode === "loading"
                  ? "animate-spin"
                  : "-rotate-90"
              }`}
            >
              <circle
                cx="38"
                cy="38"
                r="32"
                fill="none"
                stroke="rgba(255,255,255,0.12)"
                strokeWidth="4"
              />
              <circle
                cx="38"
                cy="38"
                r="32"
                fill="none"
                stroke={stroke}
                strokeWidth="4"
                strokeLinecap="round"
                strokeDasharray="201"
                strokeDashoffset={mode === "done" ? 0 : 62}
              />
            </svg>
            <div className="flex flex-col items-center">
              <span
                className="text-[10px] font-bold uppercase"
                style={{ color: stroke }}
              >
                {shortBadge(mode)}
              </span>
              <span className="font-mono text-[11px] tabular-nums text-zinc-200">
                {fmt(elapsed)}
              </span>
            </div>
          </div>
        );
      }

      case "dynamic_island":
        return (
          <div className="relative flex w-[220px] items-center justify-between whitespace-nowrap rounded-full bg-[#090a0d] px-4 py-2.5 ring-1 ring-black/20 shadow-[0_2px_8px_rgba(0,0,0,0.24),inset_0_0_0_1px_rgba(255,255,255,0.14)]">
            <span className="flex items-center gap-2">
              <StatusDot mode={mode} />
              <WaveBars
                base={[6, 13, 18, 11, 15, 7]}
                level={level}
                mode={mode}
                color="#e4e4e7"
                w={2.8}
                gap={2.2}
              />
            </span>
            <span className="font-mono text-xs font-semibold tabular-nums text-zinc-50">
              {mode === "recording" ? fmt(elapsed) : statusText}
            </span>
            <span className="absolute bottom-0 left-5 right-5 h-[2px] rounded-full bg-gradient-to-r from-transparent via-sky-400 to-transparent" />
          </div>
        );

      case "island_live_text":
        return (
          <div className="flex w-[348px] items-center justify-between gap-3 rounded-[22px] bg-[#090a0d] px-4 py-3 text-zinc-50 ring-1 ring-black/20 shadow-[0_2px_8px_rgba(0,0,0,0.24),inset_0_0_0_1px_rgba(255,255,255,0.14)]">
            <div className="flex min-w-0 flex-1 items-start gap-2.5">
              <span className="mt-1 flex shrink-0 items-center">
                <WaveBars
                  base={[6, 13, 19, 10]}
                  level={level}
                  mode={mode}
                  color="#f87171"
                  w={3}
                  gap={2}
                />
              </span>
              {showText ? (
                <LiveScrollText
                  committed={committed}
                  tentative={tentative}
                  mode={mode}
                  label={label}
                  preview={preview}
                  className="flex-1 text-xs text-zinc-100"
                />
              ) : (
                <span className="self-center whitespace-nowrap font-mono text-xs font-semibold tabular-nums text-zinc-100">
                  {statusText}
                  {mode === "recording" ? ` · ${fmt(elapsed)}` : ""}
                </span>
              )}
            </div>
            <button
              type="button"
              data-overlay-interactive="true"
              onClick={actionButtonsAllowed ? stopAction : undefined}
              className={`flex h-6 w-6 shrink-0 items-center justify-center rounded-full bg-red-500 hover:bg-red-400 ${
                actionButtonsAllowed ? "cursor-pointer" : "cursor-grab"
              }`}
              title="Stop & Paste"
            >
              <span className="block h-2 w-2 rounded-[2px] bg-white" />
            </button>
          </div>
        );

      case "top_edge_ribbon":
        return (
          <div className="flex w-[378px] items-start gap-3 rounded-b-xl rounded-t-md border border-white/15 bg-[#0c0d10]/96 px-3.5 py-2 ring-1 ring-black/15 shadow-[0_2px_8px_rgba(0,0,0,0.20)]">
            <span className="mt-1 flex shrink-0 items-center gap-2.5">
              <StatusDot mode={mode} />
              <WaveBars
                base={[5, 11, 8, 13, 6]}
                level={level}
                mode={mode}
                color="#d4d4d8"
                w={2.5}
                gap={2}
              />
            </span>
            {showText ? (
              <LiveScrollText
                committed={committed}
                tentative={tentative}
                mode={mode}
                label={label}
                preview={preview}
                className="flex-1 text-[11.5px] text-zinc-100"
              />
            ) : (
              <span className="flex-1 self-center whitespace-nowrap font-mono text-[11.5px] tabular-nums text-zinc-200">
                {statusText}
                {mode === "recording" ? ` · ${fmt(elapsed)}` : ""}
              </span>
            )}
            {actionButtonsAllowed ? (
              <button
                type="button"
                data-overlay-interactive="true"
                onClick={cancelAction}
                className="mt-0.5 shrink-0 cursor-pointer rounded border border-zinc-600 px-1.5 py-0.5 text-[10px] text-zinc-300 hover:bg-zinc-800 hover:text-white"
              >
                ESC
              </button>
            ) : (
              <span className="mt-0.5 shrink-0 rounded border border-zinc-700 px-1.5 py-0.5 text-[10px] text-zinc-400">
                ESC
              </span>
            )}
          </div>
        );

      case "floating_dock_bar":
        return (
          <div className="flex items-center gap-2.5 whitespace-nowrap rounded-2xl border border-white/15 bg-[#14151a]/96 py-2 pl-3.5 pr-2.5 ring-1 ring-black/20 shadow-[0_2px_8px_rgba(0,0,0,0.22)]">
            <Grip />
            <button
              type="button"
              data-overlay-interactive="true"
              onClick={actionButtonsAllowed ? cancelAction : undefined}
              className={`flex h-6 w-6 items-center justify-center rounded-lg bg-white/10 text-xs text-zinc-200 hover:bg-white/20 ${
                actionButtonsAllowed ? "cursor-pointer" : "cursor-grab"
              }`}
              title="Cancel"
            >
              ✕
            </button>
            <WaveBars
              base={[6, 14, 22, 16, 24, 12, 18, 9, 5]}
              level={level}
              mode={mode}
              color="#f4f4f5"
            />
            <span className="mx-0.5 font-mono text-[11.5px] tabular-nums text-zinc-300">
              {fmt(elapsed)}
            </span>
            <button
              type="button"
              data-overlay-interactive="true"
              onClick={actionButtonsAllowed ? stopAction : undefined}
              className={`rounded-lg bg-zinc-100 px-2.5 py-1 text-[11.5px] font-bold text-zinc-950 hover:bg-white ${
                actionButtonsAllowed ? "cursor-pointer" : "cursor-grab"
              }`}
            >
              Paste ↵
            </button>
          </div>
        );

      case "live_subtitle_card":
        return (
          <div className="w-[348px] rounded-2xl border border-white/15 bg-[#0b0c10]/94 px-4 py-3 ring-1 ring-black/20 shadow-[0_2px_8px_rgba(0,0,0,0.22)] backdrop-blur-md">
            <div className="mb-1 flex items-center justify-between gap-2">
              <span className="flex items-center gap-1.5 text-[10.5px] font-semibold text-red-300">
                <StatusDot mode={mode} /> {statusText}
              </span>
              <span className="flex items-center gap-2">
                {secLang && secLang !== primaryLang && (
                  <span className="rounded bg-white/10 px-1.5 py-0.5 text-[9.5px] font-semibold text-sky-300">
                    {lang}
                  </span>
                )}
                <span className="font-mono text-[10.5px] tabular-nums text-zinc-400">
                  {fmt(elapsed)}
                </span>
              </span>
            </div>
            {showText && (
              <LiveScrollText
                committed={committed}
                tentative={tentative}
                mode={mode}
                label={label}
                preview={preview}
                className="text-[13px] font-medium text-zinc-50"
              />
            )}
          </div>
        );

      case "glass_speech_bubble":
        return (
          <div className="relative pb-2">
            <div className="relative w-[336px] rounded-2xl border border-violet-500/50 bg-[#181826]/95 px-4 py-3 ring-1 ring-black/20 shadow-[0_2px_8px_rgba(0,0,0,0.20),0_0_10px_rgba(139,92,246,0.18)] backdrop-blur-md">
              <div className="mb-1 flex items-center gap-2">
                <span className="rounded-full bg-sky-400/20 px-1.5 py-0.5 text-[10px] font-bold text-sky-300">
                  {lang}
                </span>
                <span className="text-[10.5px] text-zinc-300">{statusText}</span>
              </div>
              {showText && (
                <LiveScrollText
                  committed={committed}
                  tentative={tentative}
                  mode={mode}
                  label={label}
                  preview={preview}
                  className="text-[13px] text-zinc-100"
                />
              )}
              <span className="absolute -bottom-[5px] left-7 z-10 h-3 w-3 rotate-45 border-b border-r border-violet-500/50 bg-[#181826]" />
            </div>
          </div>
        );

      case "split_action_card":
        return (
          <div className="w-[344px] overflow-hidden rounded-2xl border border-white/15 bg-[#121318]/96 ring-1 ring-black/20 shadow-[0_2px_8px_rgba(0,0,0,0.22)]">
            <div className="flex items-center justify-between border-b border-white/10 bg-white/[0.04] px-3 py-2">
              <span className="flex items-center gap-2">
                <Grip />
                <StatusDot mode={mode} />
                <span className="text-[11px] font-semibold text-zinc-50">
                  {statusText}
                  {mode === "recording" ? ` · ${fmt(elapsed)}` : ""}
                </span>
              </span>
              <span className="rounded bg-white/10 px-1.5 py-0.5 text-[10px] font-semibold text-zinc-200">
                {lang}
              </span>
            </div>
            <div className="flex items-end justify-between gap-2.5 px-3 py-2.5">
              {showText ? (
                <LiveScrollText
                  committed={committed}
                  tentative={tentative}
                  mode={mode}
                  label={label}
                  preview={preview}
                  className="flex-1 self-center text-xs text-zinc-100"
                />
              ) : (
                <span className="flex-1 self-center text-xs text-zinc-400">
                  {mode === "recording" ? "Dictating…" : statusText}
                </span>
              )}
              <span className="flex shrink-0 gap-1.5">
                <button
                  type="button"
                  data-overlay-interactive="true"
                  onClick={actionButtonsAllowed ? cancelAction : undefined}
                  className={`rounded-md border border-zinc-600 px-2 py-1 text-[10.5px] text-zinc-200 hover:bg-zinc-800 ${
                    actionButtonsAllowed ? "cursor-pointer" : "cursor-grab"
                  }`}
                >
                  Cancel
                </button>
                <button
                  type="button"
                  data-overlay-interactive="true"
                  onClick={actionButtonsAllowed ? stopAction : undefined}
                  className={`rounded-md bg-zinc-50 px-2.5 py-1 text-[10.5px] font-bold text-zinc-950 hover:bg-white ${
                    actionButtonsAllowed ? "cursor-pointer" : "cursor-grab"
                  }`}
                >
                  Stop
                </button>
              </span>
            </div>
          </div>
        );

      case "terminal_box":
        return (
          <div className="w-[344px] rounded-lg border border-emerald-500/55 bg-[#090d0b]/96 px-3.5 py-2.5 font-mono ring-1 ring-black/20 shadow-[0_2px_8px_rgba(0,0,0,0.22),0_0_10px_rgba(16,185,129,0.20)]">
            <div className="mb-1 flex items-center justify-between text-[11px] text-emerald-400">
              <span>
                ● [
                {mode === "recording"
                  ? `REC ${fmtPad(elapsed)}`
                  : statusText.toUpperCase()}
                ] tinyvoice
              </span>
              <span className="text-emerald-500">{lang}</span>
            </div>
            {showText && (
              <LiveScrollText
                committed={committed}
                tentative={tentative}
                mode={mode}
                label={label}
                preview={preview}
                className="text-xs text-emerald-100"
                prefix={<span className="text-emerald-400">&gt; </span>}
                suffix={
                  mode === "recording" ? (
                    <span className="ml-1 inline-block h-3 w-1.5 animate-pulse bg-emerald-400 align-middle" />
                  ) : null
                }
              />
            )}
          </div>
        );

      case "braun_hardware":
        return (
          <div className="flex items-center gap-3.5 whitespace-nowrap rounded-xl border border-[#45474e] bg-gradient-to-b from-[#2b2c30] to-[#1c1d21] px-4 py-2.5 ring-1 ring-black/20 shadow-[0_2px_8px_rgba(0,0,0,0.22),inset_0_1px_0_rgba(255,255,255,0.16)]">
            <span
              className={`h-2.5 w-2.5 shrink-0 rounded-full ${
                mode === "recording"
                  ? "animate-pulse bg-[#ff5a26] shadow-[0_0_6px_#ff5a26]"
                  : mode === "processing"
                    ? "bg-sky-400"
                    : mode === "done"
                      ? "bg-emerald-400"
                      : "bg-amber-400"
              }`}
            />
            <div
              className="h-5 w-16 shrink-0 rounded border border-[#35373d] bg-[#111214]"
              style={{
                backgroundImage:
                  "radial-gradient(#52525b 1.1px,transparent 1.1px)",
                backgroundSize: "6px 6px",
              }}
            />
            <span className="rounded border border-[#3a2e14] bg-[#0e0c08] px-2 py-0.5 font-mono text-sm font-bold tracking-wider text-amber-400">
              {fmtPad(elapsed)}
            </span>
          </div>
        );

      case "aurora_glow_bar":
        return (
          <div className="relative flex w-[256px] items-center gap-3 overflow-hidden whitespace-nowrap rounded-2xl border border-white/15 bg-[#07070c] px-4 pb-3.5 pt-2.5 ring-1 ring-black/20 shadow-[0_2px_8px_rgba(0,0,0,0.22),0_3px_10px_rgba(139,92,246,0.24)]">
            <WaveBars
              base={[6, 13, 20, 12, 16, 7]}
              level={level}
              mode={mode}
              color="linear-gradient(180deg,#67e8f9,#a78bfa)"
            />
            <span className="text-[13px] font-semibold text-violet-50">
              {statusText}
            </span>
            <span className="ml-auto font-mono text-[11.5px] tabular-nums text-slate-300">
              {fmt(elapsed)}
            </span>
            <span className="absolute bottom-0 left-0 right-0 h-[3.5px] bg-gradient-to-r from-cyan-400 via-indigo-400 to-pink-500" />
          </div>
        );

      case "vertical_side_rail":
        return (
          <div className="flex flex-col items-center gap-2.5 rounded-full border border-white/15 bg-[#0f1014]/96 px-2.5 py-3 ring-1 ring-black/20 shadow-[0_2px_8px_rgba(0,0,0,0.22)]">
            <Grip />
            <StatusDot mode={mode} />
            <WaveBars
              base={[6, 12, 18, 12, 6]}
              level={level}
              mode={mode}
              color="#e4e4e7"
              w={2.5}
              gap={2}
            />
            <span className="font-mono text-[10px] tabular-nums text-zinc-200">
              {fmt(elapsed)}
            </span>
            <button
              type="button"
              data-overlay-interactive="true"
              onClick={actionButtonsAllowed ? stopAction : undefined}
              className={`flex h-6 w-6 items-center justify-center rounded-full bg-zinc-50 hover:bg-white ${
                actionButtonsAllowed ? "cursor-pointer" : "cursor-grab"
              }`}
              title="Stop & Paste"
            >
              <span className="block h-2 w-2 rounded-[2px] bg-zinc-950" />
            </button>
          </div>
        );

      case "dual_tone_split_pill":
        return (
          <div className="flex items-stretch overflow-hidden whitespace-nowrap rounded-full border border-white/15 ring-1 ring-black/15 shadow-[0_2px_8px_rgba(0,0,0,0.20)]">
            <div
              className={`flex items-center gap-1.5 px-3.5 py-2.5 text-xs font-extrabold tracking-wide text-white ${
                mode === "processing"
                  ? "bg-sky-600"
                  : mode === "done"
                    ? "bg-emerald-600"
                    : mode === "loading"
                      ? "bg-amber-600"
                      : mode === "error"
                        ? "bg-rose-600"
                        : "bg-red-600"
              }`}
            >
              <span className="h-2 w-2 rounded-full bg-white" />
              {shortBadge(mode)}
            </div>
            <div className="flex items-center gap-2.5 bg-[#0b0c0e] px-3.5 py-2.5 text-zinc-100">
              <WaveBars
                base={[6, 13, 18, 11, 7]}
                level={level}
                mode={mode}
                color="#f4f4f5"
              />
              <span className="font-mono text-xs tabular-nums text-zinc-200">
                {fmt(elapsed)}
              </span>
            </div>
          </div>
        );

      case "mono_titanium_pill":
      default:
        return (
          <div className="flex items-center gap-2.5 whitespace-nowrap rounded-full border border-white/15 bg-[#111216]/96 px-4 py-2.5 text-zinc-100 ring-1 ring-black/20 shadow-[0_2px_8px_rgba(0,0,0,0.22)]">
            <Grip />
            <StatusDot mode={mode} />
            <span className="text-[13px] font-semibold tracking-tight">
              {statusText}
            </span>
            {mode === "recording" && (
              <span className="font-mono text-xs tabular-nums text-zinc-300">
                {fmt(elapsed)}
              </span>
            )}
          </div>
        );
    }
  };

  const showDrawer = !preview && showText && !meta.hasLiveText && hasLive;
  const lightDrawer = style === "porcelain_light";
  const frostedDrawer = style === "frosted_glass_pill";

  return (
    <div
      data-overlay-card="true"
      data-overlay-interactive="true"
      className="flex flex-col items-center gap-2"
    >
      {renderCard()}
      {showDrawer && (
        <div
          className={`w-[308px] rounded-xl px-3.5 py-2 text-xs ${
            lightDrawer
              ? "border border-zinc-300 bg-[#fafafc]/98 text-zinc-900 ring-1 ring-black/[0.06] shadow-[0_2px_8px_rgba(0,0,0,0.14)]"
              : frostedDrawer
                ? "border border-white/22 bg-[#141720]/82 text-zinc-50 ring-1 ring-black/25 shadow-[0_2px_8px_rgba(0,0,0,0.22),inset_0_1px_0_rgba(255,255,255,0.22)] backdrop-blur-xl"
                : "border border-white/15 bg-[#0e1015]/94 text-zinc-100 ring-1 ring-black/20 shadow-[0_2px_8px_rgba(0,0,0,0.22)] backdrop-blur-md"
          }`}
        >
          {secLang && secLang !== primaryLang && (
            <div className="mb-1 flex items-center justify-end">
              <span
                className={`rounded px-1.5 py-0.5 text-[9.5px] font-semibold ${
                  lightDrawer
                    ? "bg-sky-500/15 text-sky-700"
                    : "bg-sky-500/15 text-sky-300"
                }`}
              >
                {lang}
              </span>
            </div>
          )}
          <LiveScrollText
            committed={committed}
            tentative={tentative}
            mode={mode}
            label={label}
            preview={false}
            light={lightDrawer}
          />
        </div>
      )}
    </div>
  );
}
