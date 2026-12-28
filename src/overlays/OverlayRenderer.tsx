import type { OverlayStyle } from "../types";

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
    mode === "recording" ? Math.max(0.35, Math.min(1, 0.35 + level * 1.15)) : mode === "processing" ? 0.48 : 0.28;
  return (
    <span
      className="inline-flex items-center"
      style={{ gap: `${gap}px`, height: `${Math.max(...base)}px` }}
    >
      {base.map((maxH, i) => {
        const wave = mode === "recording" ? 0.72 + 0.28 * Math.sin(i * 1.4 + level * 12) : 0.65;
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

function Grip({ color = "rgba(255,255,255,0.3)" }: { color?: string }) {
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

function StatusDot({ mode }: { mode: OverlayMode }) {
  const cls =
    mode === "recording"
      ? "bg-red-500 animate-pulse shadow-[0_0_10px_rgba(239,68,68,0.88)]"
      : mode === "processing"
        ? "border-2 border-sky-400 border-t-transparent animate-spin bg-transparent"
        : mode === "loading"
          ? "bg-amber-400 animate-pulse"
          : mode === "done"
            ? "bg-emerald-400"
            : mode === "error"
              ? "bg-rose-500"
              : "bg-zinc-400";
  return <span className={`block h-2.5 w-2.5 shrink-0 rounded-full ${cls}`} />;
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
  preview = false,
  onStop,
  onCancel,
}: OverlayRenderProps) {
  const lang = (language || "en").toUpperCase();
  const hasLive = committed.trim().length > 0 || tentative.trim().length > 0;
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

  const liveNode = (light = false) =>
    hasLive ? (
      <>
        <span>{committed}</span>
        <span className={light ? "text-zinc-500" : "text-zinc-400"}>
          {tentative}
        </span>
      </>
    ) : (
      <span className={light ? "text-zinc-400" : "text-zinc-500"}>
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
    );

  const actionButtonsAllowed = !preview && (mode === "recording" || mode === "loading");

  switch (style) {
    case "frosted_glass_pill":
      return (
        <div className="flex items-center gap-3 rounded-full border border-white/30 bg-white/15 px-4 py-2.5 text-white shadow-[0_12px_32px_rgba(0,0,0,0.48),inset_0_1px_0_rgba(255,255,255,0.34)] backdrop-blur-xl">
          <StatusDot mode={mode} />
          <WaveBars base={[7, 15, 22, 13, 19, 10]} level={level} mode={mode} color="#fff" />
          <span className="font-mono text-xs tabular-nums text-white/90">
            {mode === "recording" ? fmt(elapsed) : statusText}
          </span>
        </div>
      );

    case "live_bars_capsule":
      return (
        <div className="flex items-center gap-3.5 rounded-full border border-white/15 bg-[#0c0d10]/95 px-4 py-2.5 text-zinc-100 shadow-[0_12px_30px_rgba(0,0,0,0.65)]">
          <WaveBars
            base={[6, 12, 22, 26, 18, 12, 6]}
            level={level}
            mode={mode}
            color="linear-gradient(180deg,#ffffff,#71717a)"
            w={4}
            gap={3.5}
          />
          <span className="font-mono text-xs tabular-nums text-zinc-300">
            {mode === "recording" ? fmt(elapsed) : statusText}
          </span>
          {actionButtonsAllowed ? (
            <button
              type="button"
              onClick={cancelAction}
              className="flex h-5 w-5 items-center justify-center rounded-full bg-white/10 text-[10px] text-zinc-300 hover:bg-white/20"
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
        <div className="flex items-center gap-2.5 rounded-full border border-black/10 bg-[#fafafc]/95 px-4 py-2.5 text-[#111214] shadow-[0_14px_34px_rgba(0,0,0,0.46)]">
          <Grip color="rgba(0,0,0,0.28)" />
          <StatusDot mode={mode} />
          <span className="text-[13px] font-bold tracking-tight">{statusText}</span>
          {mode === "recording" && (
            <span className="font-mono text-xs tabular-nums text-zinc-600">{fmt(elapsed)}</span>
          )}
        </div>
      );

    case "titanium_orb":
      return (
        <div className="relative flex h-[86px] w-[86px] items-center justify-center">
          <div
            className={`absolute inset-1 rounded-full border-2 ${
              mode === "recording"
                ? "animate-pulse border-red-500/50 shadow-[0_0_22px_rgba(239,68,68,0.3)]"
                : mode === "processing"
                  ? "border-sky-400/50"
                  : mode === "done"
                    ? "border-emerald-400/50"
                    : "border-zinc-500/30"
            }`}
          />
          <button
            type="button"
            onClick={actionButtonsAllowed ? stopAction : undefined}
            className="flex h-[62px] w-[62px] items-center justify-center rounded-full border border-white/20 bg-[radial-gradient(circle_at_35%_30%,#27282e,#0b0c0e)] shadow-[0_10px_28px_rgba(0,0,0,0.68)]"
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
          <span className="absolute right-2.5 top-2.5 h-3 w-3 rounded-full border-2 border-[#0b0c0e] bg-red-500 shadow-[0_0_8px_#ef4444]" />
        </div>
      );

    case "radar_ripple":
      return (
        <div className="flex flex-col items-center gap-1.5">
          <div className="relative flex h-[76px] w-[76px] items-center justify-center">
            <span
              className={`absolute inset-0 rounded-full border-[1.5px] ${
                mode === "recording"
                  ? "animate-ping border-red-400/30"
                  : "border-zinc-500/20"
              }`}
            />
            <span
              className={`absolute inset-3 rounded-full border-[1.5px] ${
                mode === "recording" ? "border-red-400/50" : "border-sky-400/35"
              }`}
            />
            <button
              type="button"
              onClick={actionButtonsAllowed ? stopAction : undefined}
              className={`flex h-8 w-8 items-center justify-center rounded-full shadow-[0_0_20px_rgba(239,68,68,0.75)] ${
                mode === "processing"
                  ? "bg-sky-500"
                  : mode === "done"
                    ? "bg-emerald-500"
                    : "bg-red-500"
              }`}
            >
              <span className="block h-2.5 w-2.5 rounded-[2px] bg-white" />
            </button>
          </div>
          <span className="rounded-full border border-white/10 bg-black/75 px-2 py-0.5 font-mono text-[11px] tabular-nums text-zinc-200">
            {mode === "recording" ? fmt(elapsed) : statusText}
          </span>
        </div>
      );

    case "micro_corner_chip":
      return (
        <div className="flex items-center gap-2 rounded-lg border border-red-500/45 bg-[#0f1014]/95 px-3 py-1.5 shadow-[0_6px_20px_rgba(0,0,0,0.62)]">
          <StatusDot mode={mode} />
          <span className="text-[11px] font-bold uppercase tracking-wider text-red-300">
            {mode === "recording"
              ? "REC"
              : mode === "processing"
                ? "PROC"
                : mode === "loading"
                  ? "LOAD"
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
              : "#f59e0b";
      return (
        <div className="relative flex h-[76px] w-[76px] items-center justify-center rounded-full bg-[#111216] shadow-[0_12px_30px_rgba(0,0,0,0.68)]">
          <svg
            width="76"
            height="76"
            viewBox="0 0 76 76"
            className={`absolute inset-0 ${mode === "processing" || mode === "loading" ? "animate-spin" : "-rotate-90"}`}
          >
            <circle cx="38" cy="38" r="32" fill="none" stroke="rgba(255,255,255,0.1)" strokeWidth="4" />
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
            <span className="text-[10px] font-bold uppercase" style={{ color: stroke }}>
              {mode === "recording" ? "REC" : mode === "processing" ? "PROC" : mode === "loading" ? "LOAD" : "OK"}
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
        <div className="relative flex w-[220px] items-center justify-between rounded-full bg-black px-4 py-2.5 shadow-[0_14px_34px_rgba(0,0,0,0.82),inset_0_0_0_1px_rgba(255,255,255,0.12)]">
          <span className="flex items-center gap-2">
            <StatusDot mode={mode} />
            <WaveBars base={[6, 13, 18, 11, 15, 7]} level={level} mode={mode} color="#e4e4e7" w={2.8} gap={2.2} />
          </span>
          <span className="font-mono text-xs font-semibold tabular-nums text-zinc-50">
            {mode === "recording" ? fmt(elapsed) : statusText}
          </span>
          <span className="absolute bottom-0 left-5 right-5 h-[2px] rounded-full bg-gradient-to-r from-transparent via-sky-400 to-transparent" />
        </div>
      );

    case "island_live_text":
      return (
        <div className="flex w-[348px] items-center justify-between gap-3 rounded-[22px] bg-black px-4 py-3 text-zinc-50 shadow-[0_16px_40px_rgba(0,0,0,0.8),inset_0_0_0_1px_rgba(255,255,255,0.13)]">
          <div className="flex min-w-0 flex-1 items-center gap-2.5">
            <WaveBars base={[6, 13, 19, 10]} level={level} mode={mode} color="#f87171" w={3} gap={2} />
            <span className="truncate text-xs leading-snug text-zinc-200">
              {liveNode()}
            </span>
          </div>
          <button
            type="button"
            onClick={actionButtonsAllowed ? stopAction : undefined}
            className="flex h-6 w-6 shrink-0 items-center justify-center rounded-full bg-red-500 hover:bg-red-400"
            title="Stop & Paste"
          >
            <span className="block h-2 w-2 rounded-[2px] bg-white" />
          </button>
        </div>
      );

    case "top_edge_ribbon":
      return (
        <div className="flex w-[378px] items-center gap-3 rounded-b-xl rounded-t-md border border-white/15 bg-[#0c0d10]/95 px-3.5 py-2 shadow-[0_10px_26px_rgba(0,0,0,0.65)]">
          <StatusDot mode={mode} />
          <WaveBars base={[5, 11, 8, 13, 6]} level={level} mode={mode} color="#d4d4d8" w={2.5} gap={2} />
          <span className="min-w-0 flex-1 truncate text-[11.5px] text-zinc-200">
            {liveNode()}
          </span>
          {actionButtonsAllowed ? (
            <button
              type="button"
              onClick={cancelAction}
              className="rounded border border-zinc-700 px-1.5 py-0.5 text-[10px] text-zinc-400 hover:text-white"
            >
              ESC
            </button>
          ) : (
            <span className="rounded border border-zinc-800 px-1.5 py-0.5 text-[10px] text-zinc-500">
              ESC
            </span>
          )}
        </div>
      );

    case "floating_dock_bar":
      return (
        <div className="flex items-center gap-2.5 rounded-2xl border border-white/15 bg-[#14151a]/95 py-2 pl-3.5 pr-2.5 shadow-[0_16px_38px_rgba(0,0,0,0.68)]">
          <Grip />
          <button
            type="button"
            onClick={actionButtonsAllowed ? cancelAction : undefined}
            className="flex h-6 w-6 items-center justify-center rounded-lg bg-white/10 text-xs text-zinc-300 hover:bg-white/20"
            title="Cancel"
          >
            ✕
          </button>
          <WaveBars base={[6, 14, 22, 16, 24, 12, 18, 9, 5]} level={level} mode={mode} color="#f4f4f5" />
          <span className="mx-0.5 font-mono text-[11.5px] tabular-nums text-zinc-400">
            {fmt(elapsed)}
          </span>
          <button
            type="button"
            onClick={actionButtonsAllowed ? stopAction : undefined}
            className="rounded-lg bg-zinc-100 px-2.5 py-1 text-[11.5px] font-bold text-zinc-950 hover:bg-white"
          >
            Paste ↵
          </button>
        </div>
      );

    case "live_subtitle_card":
      return (
        <div className="w-[348px] rounded-2xl border border-white/12 bg-[#090a0d]/90 px-4 py-3 shadow-[0_14px_36px_rgba(0,0,0,0.65)] backdrop-blur-md">
          <div className="mb-1 flex items-center justify-between">
            <span className="flex items-center gap-1.5 text-[10.5px] font-semibold text-red-300">
              <StatusDot mode={mode} /> {statusText}
            </span>
            <span className="font-mono text-[10.5px] tabular-nums text-zinc-500">
              {fmt(elapsed)}
            </span>
          </div>
          <div className="line-clamp-2 text-[13px] font-medium leading-snug text-zinc-50">
            {liveNode()}
          </div>
        </div>
      );

    case "glass_speech_bubble":
      return (
        <div className="relative w-[336px] rounded-2xl border border-violet-500/45 bg-[#181826]/88 px-4 py-3 shadow-[0_14px_36px_rgba(0,0,0,0.6),0_0_24px_rgba(56,189,248,0.14)] backdrop-blur-md">
          <div className="mb-1 flex items-center gap-2">
            <span className="rounded-full bg-sky-400/20 px-1.5 py-0.5 text-[10px] font-bold text-sky-300">
              {lang}
            </span>
            <span className="text-[10.5px] text-zinc-400">{statusText}</span>
          </div>
          <div className="line-clamp-2 text-[13px] leading-snug text-zinc-100">
            {liveNode()}
          </div>
          <span className="absolute -bottom-[6px] left-7 h-3 w-3 rotate-45 border-b border-r border-violet-500/45 bg-[#181826]/95" />
        </div>
      );

    case "split_action_card":
      return (
        <div className="w-[344px] overflow-hidden rounded-2xl border border-white/15 bg-[#121318]/95 shadow-[0_16px_38px_rgba(0,0,0,0.7)]">
          <div className="flex items-center justify-between border-b border-white/10 bg-white/[0.04] px-3 py-2">
            <span className="flex items-center gap-2">
              <Grip />
              <StatusDot mode={mode} />
              <span className="text-[11px] font-semibold text-zinc-50">
                {statusText}
                {mode === "recording" ? ` · ${fmt(elapsed)}` : ""}
              </span>
            </span>
            <span className="rounded bg-white/10 px-1.5 py-0.5 text-[10px] font-semibold text-zinc-300">
              {lang}
            </span>
          </div>
          <div className="flex items-center justify-between gap-2.5 px-3 py-2.5">
            <span className="min-w-0 flex-1 truncate text-xs text-zinc-200">
              {liveNode()}
            </span>
            <span className="flex shrink-0 gap-1.5">
              <button
                type="button"
                onClick={actionButtonsAllowed ? cancelAction : undefined}
                className="rounded-md border border-zinc-700 px-2 py-1 text-[10.5px] text-zinc-300 hover:bg-zinc-800"
              >
                Cancel
              </button>
              <button
                type="button"
                onClick={actionButtonsAllowed ? stopAction : undefined}
                className="rounded-md bg-zinc-50 px-2.5 py-1 text-[10.5px] font-bold text-zinc-950 hover:bg-white"
              >
                Stop
              </button>
            </span>
          </div>
        </div>
      );

    case "terminal_box":
      return (
        <div className="w-[344px] rounded-lg border border-emerald-500/50 bg-[#090d0b]/95 px-3.5 py-2.5 font-mono shadow-[0_12px_32px_rgba(0,0,0,0.72),0_0_18px_rgba(16,185,129,0.12)]">
          <div className="mb-1 flex items-center justify-between text-[11px] text-emerald-400">
            <span>
              ● [{mode === "recording" ? `REC ${fmtPad(elapsed)}` : statusText.toUpperCase()}] tinyvoice
            </span>
            <span className="text-emerald-700">{lang}</span>
          </div>
          <div className="truncate text-xs text-emerald-100">
            &gt; {liveNode()}
            {mode === "recording" && (
              <span className="ml-1 inline-block h-3 w-1.5 animate-pulse bg-emerald-400 align-middle" />
            )}
          </div>
        </div>
      );

    case "braun_hardware":
      return (
        <div className="flex items-center gap-3.5 rounded-xl border border-[#45474e] bg-gradient-to-b from-[#2b2c30] to-[#1c1d21] px-4 py-2.5 shadow-[0_12px_28px_rgba(0,0,0,0.7),inset_0_1px_0_rgba(255,255,255,0.14)]">
          <span
            className={`h-2.5 w-2.5 rounded-full ${
              mode === "recording"
                ? "animate-pulse bg-[#ff5a26] shadow-[0_0_10px_#ff5a26]"
                : mode === "processing"
                  ? "bg-sky-400"
                  : mode === "done"
                    ? "bg-emerald-400"
                    : "bg-amber-400"
            }`}
          />
          <div
            className="h-5 w-16 rounded border border-[#35373d] bg-[#111214]"
            style={{
              backgroundImage: "radial-gradient(#52525b 1.1px,transparent 1.1px)",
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
        <div className="relative flex w-[256px] items-center gap-3 overflow-hidden rounded-2xl border border-white/10 bg-[#07070c] px-4 pb-3.5 pt-2.5 shadow-[0_16px_38px_rgba(0,0,0,0.78),0_8px_26px_rgba(139,92,246,0.22)]">
          <WaveBars
            base={[6, 13, 20, 12, 16, 7]}
            level={level}
            mode={mode}
            color="linear-gradient(180deg,#67e8f9,#a78bfa)"
          />
          <span className="text-[13px] font-semibold text-violet-50">{statusText}</span>
          <span className="ml-auto font-mono text-[11.5px] tabular-nums text-slate-400">
            {fmt(elapsed)}
          </span>
          <span className="absolute bottom-0 left-0 right-0 h-[3.5px] bg-gradient-to-r from-cyan-400 via-indigo-400 to-pink-500" />
        </div>
      );

    case "vertical_side_rail":
      return (
        <div className="flex flex-col items-center gap-2.5 rounded-full border border-white/15 bg-[#0f1014]/95 px-2.5 py-3 shadow-[0_12px_30px_rgba(0,0,0,0.7)]">
          <Grip />
          <StatusDot mode={mode} />
          <WaveBars base={[6, 12, 18, 12, 6]} level={level} mode={mode} color="#e4e4e7" w={2.5} gap={2} />
          <span className="font-mono text-[10px] tabular-nums text-zinc-300">
            {fmt(elapsed)}
          </span>
          <button
            type="button"
            onClick={actionButtonsAllowed ? stopAction : undefined}
            className="flex h-6 w-6 items-center justify-center rounded-full bg-zinc-50 hover:bg-white"
            title="Stop & Paste"
          >
            <span className="block h-2 w-2 rounded-[2px] bg-zinc-950" />
          </button>
        </div>
      );

    case "dual_tone_split_pill":
      return (
        <div className="flex items-stretch overflow-hidden rounded-full border border-white/15 shadow-[0_14px_34px_rgba(0,0,0,0.68)]">
          <div
            className={`flex items-center gap-1.5 px-3.5 py-2.5 text-xs font-extrabold tracking-wide text-white ${
              mode === "processing"
                ? "bg-sky-600"
                : mode === "done"
                  ? "bg-emerald-600"
                  : mode === "loading"
                    ? "bg-amber-600"
                    : "bg-red-600"
            }`}
          >
            <span className="h-2 w-2 rounded-full bg-white" />
            {mode === "recording" ? "REC" : mode === "processing" ? "PROC" : mode === "loading" ? "LOAD" : "OK"}
          </div>
          <div className="flex items-center gap-2.5 bg-[#0b0c0e] px-3.5 py-2.5 text-zinc-100">
            <WaveBars base={[6, 13, 18, 11, 7]} level={level} mode={mode} color="#f4f4f5" />
            <span className="font-mono text-xs tabular-nums text-zinc-300">
              {fmt(elapsed)}
            </span>
          </div>
        </div>
      );

    case "mono_titanium_pill":
    default:
      return (
        <div className="flex items-center gap-2.5 rounded-full border border-white/15 bg-[#111216]/95 px-4 py-2.5 text-zinc-100 shadow-[0_12px_32px_rgba(0,0,0,0.64)]">
          <Grip />
          <StatusDot mode={mode} />
          <span className="text-[13px] font-semibold tracking-tight">{statusText}</span>
          {mode === "recording" && (
            <span className="font-mono text-xs tabular-nums text-zinc-400">
              {fmt(elapsed)}
            </span>
          )}
        </div>
      );
  }
}
