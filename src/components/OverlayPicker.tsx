import { useState, type CSSProperties } from "react";
import { Eye, Move } from "lucide-react";
import { OVERLAY_CATALOG } from "../overlays/catalog";
import OverlayRenderer from "../overlays/OverlayRenderer";
import type { OverlayStyle } from "../types";

type BackdropMode = "dark" | "white" | "grid";

const BACKDROP_STYLE: Record<BackdropMode, CSSProperties> = {
  dark: {
    background:
      "radial-gradient(circle at 20% 20%, rgba(56,189,248,0.09), transparent 45%), linear-gradient(145deg,#181c24,#0f1115)",
  },
  white: {
    background: "#ffffff",
  },
  grid: {
    backgroundColor: "#e4e4e7",
    backgroundImage:
      "linear-gradient(45deg,#cbd5e1 25%,transparent 25%),linear-gradient(-45deg,#cbd5e1 25%,transparent 25%),linear-gradient(45deg,transparent 75%,#cbd5e1 75%),linear-gradient(-45deg,transparent 75%,#cbd5e1 75%)",
    backgroundSize: "16px 16px",
    backgroundPosition: "0 0, 0 8px, 8px -8px, -8px 0",
  },
};

export default function OverlayPicker({
  value,
  language,
  onSelect,
  onPreviewOnScreen,
}: {
  value: OverlayStyle;
  language: string;
  onSelect: (style: OverlayStyle) => Promise<void>;
  onPreviewOnScreen: () => Promise<void>;
}) {
  const [expanded, setExpanded] = useState(false);
  const [backdrop, setBackdrop] = useState<BackdropMode>("white");

  const emptyTextCls =
    backdrop === "dark" ? "text-zinc-400" : "text-zinc-600";

  return (
    <div className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <div className="font-medium">Floating overlay</div>
          <div className="text-xs text-zinc-500">
            Drag anywhere on screen to reposition · Live text shown on styles marked{" "}
            <span className="text-sky-300">LIVE</span>
          </div>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <div
            className="flex items-center rounded-lg border border-zinc-800 bg-[#0d0f14] p-0.5 text-[11px]"
            role="group"
            aria-label="Preview backdrop"
          >
            {(["dark", "white", "grid"] as BackdropMode[]).map((mode) => (
              <button
                key={mode}
                type="button"
                onClick={() => setBackdrop(mode)}
                className={`rounded-md px-2 py-1 capitalize transition ${
                  backdrop === mode
                    ? "bg-zinc-100 font-semibold text-zinc-950"
                    : "text-zinc-400 hover:text-zinc-100"
                }`}
              >
                {mode}
              </button>
            ))}
          </div>

          {value !== "none" && (
            <button
              type="button"
              onClick={() => void onPreviewOnScreen()}
              className="flex items-center gap-1.5 rounded-lg border border-zinc-700 px-2.5 py-1.5 text-xs text-zinc-200 hover:bg-zinc-800"
            >
              <Move className="h-3.5 w-3.5" /> Test &amp; Move
            </button>
          )}
          <button
            type="button"
            onClick={() => setExpanded((e) => !e)}
            className="flex items-center gap-1.5 rounded-lg bg-zinc-100 px-3 py-1.5 text-xs font-medium text-zinc-950 hover:bg-white"
          >
            <Eye className="h-3.5 w-3.5" />
            {expanded ? "Hide previews" : "Choose style (20)"}
          </button>
        </div>
      </div>

      {/* Selected style live preview card */}
      <div
        className="relative flex min-h-[132px] items-center justify-center overflow-hidden rounded-xl border border-zinc-800"
        style={BACKDROP_STYLE[backdrop]}
      >
        {value === "none" ? (
          <span className={`text-xs ${emptyTextCls}`}>
            Floating overlay is Off
          </span>
        ) : (
          <div className="pointer-events-none flex items-center justify-center p-6">
            <OverlayRenderer
              style={value}
              mode="recording"
              label="Recording"
              elapsed={8}
              level={0.62}
              committed="Testing live "
              tentative="dictation…"
              language={language}
              preview
            />
          </div>
        )}
      </div>

      {/* Expandable 20-style visual preview picker */}
      {expanded && (
        <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
          <button
            type="button"
            onClick={() => void onSelect("none")}
            className={`flex h-[134px] flex-col items-center justify-center gap-1 rounded-xl border text-xs transition ${
              value === "none"
                ? "border-sky-400 bg-sky-500/10 text-sky-200"
                : "border-zinc-800 bg-[#0d0f14] text-zinc-400 hover:border-zinc-600"
            }`}
          >
            <span className="font-semibold">Off</span>
            <span className="text-[11px] text-zinc-500">
              No floating overlay
            </span>
          </button>

          {OVERLAY_CATALOG.map((item) => {
            const active = value === item.id;
            const scale =
              item.width > 340
                ? 0.68
                : item.height > 180
                  ? 0.45
                  : item.height > 145
                    ? 0.68
                    : 0.78;
            return (
              <button
                key={item.id}
                type="button"
                onClick={() => void onSelect(item.id)}
                className={`group flex flex-col overflow-hidden rounded-xl border text-left transition ${
                  active
                    ? "border-sky-400 ring-1 ring-sky-400/50"
                    : "border-zinc-800 hover:border-zinc-600"
                }`}
              >
                <div
                  className="relative flex h-[106px] w-full items-center justify-center overflow-hidden"
                  style={BACKDROP_STYLE[backdrop]}
                >
                  <div
                    className="pointer-events-none flex items-center justify-center"
                    style={{ transform: `scale(${scale})` }}
                  >
                    <OverlayRenderer
                      style={item.id}
                      mode="recording"
                      label="Recording"
                      elapsed={8}
                      level={0.62}
                      committed="Actual live "
                      tentative="speech…"
                      language={language}
                      preview
                    />
                  </div>
                </div>
                <div className="flex items-center justify-between bg-[#101217] px-2.5 py-1.5 text-[11px]">
                  <span className="font-medium text-zinc-200">
                    <span className="mr-1.5 font-mono text-zinc-500">
                      {item.num}
                    </span>
                    {item.name}
                  </span>
                  {item.hasLiveText && (
                    <span className="rounded bg-sky-500/15 px-1.5 py-0.5 text-[9px] font-bold tracking-wide text-sky-300">
                      LIVE
                    </span>
                  )}
                </div>
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
}
