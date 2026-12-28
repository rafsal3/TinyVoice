import React, { useEffect, useRef, useState } from "react";
import ReactDOM from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import OverlayRenderer, { type OverlayMode } from "./overlays/OverlayRenderer";
import type { OverlayStyle } from "./types";
import "./index.css";

interface PillEvent {
  mode: OverlayMode;
  label: string;
}

interface OverlayConfigEvent {
  style: OverlayStyle;
  language: string;
}

function StatusPillApp() {
  const [style, setStyle] = useState<OverlayStyle>("mono_titanium_pill");
  const [language, setLanguage] = useState("en");
  const [mode, setMode] = useState<OverlayMode>("idle");
  const [label, setLabel] = useState("Ready");
  const [elapsed, setElapsed] = useState(0);
  const [level, setLevel] = useState(0);
  const [partial, setPartial] = useState({ committed: "", tentative: "" });
  const saveTimerRef = useRef<number | null>(null);

  useEffect(() => {
    const win = getCurrentWindow();
    const unlisteners: Array<() => void> = [];

    const init = async () => {
      try {
        const cfg = await invoke<OverlayConfigEvent>("get_overlay_config");
        setStyle(cfg.style);
        setLanguage(cfg.language);
      } catch {
        // fallback defaults
      }

      unlisteners.push(
        await listen<PillEvent>("tinyvoice://pill", (e) => {
          setMode(e.payload.mode);
          setLabel(e.payload.label);
          if (e.payload.mode === "recording" || e.payload.mode === "loading") {
            setElapsed(0);
            setPartial({ committed: "", tentative: "" });
          }
          if (e.payload.mode === "idle" || e.payload.mode === "canceled") {
            setLevel(0);
          }
        }),
      );
      unlisteners.push(
        await listen<OverlayConfigEvent>("tinyvoice://overlay-config", (e) => {
          setStyle(e.payload.style);
          setLanguage(e.payload.language);
        }),
      );
      unlisteners.push(
        await listen<{ committed: string; tentative: string }>(
          "tinyvoice://partial",
          (e) => {
            setPartial(e.payload);
          },
        ),
      );
      unlisteners.push(
        await listen<number>("tinyvoice://level", (e) => {
          setLevel(e.payload);
        }),
      );
      unlisteners.push(
        await win.onMoved(({ payload }) => {
          if (saveTimerRef.current) window.clearTimeout(saveTimerRef.current);
          saveTimerRef.current = window.setTimeout(() => {
            void invoke("save_overlay_position", {
              x: payload.x,
              y: payload.y,
            });
          }, 250);
        }),
      );
    };

    void init();
    return () => {
      if (saveTimerRef.current) window.clearTimeout(saveTimerRef.current);
      for (const fn of unlisteners) fn();
    };
  }, []);

  useEffect(() => {
    if (mode !== "recording") return;
    const id = window.setInterval(() => setElapsed((t) => t + 1), 1000);
    return () => window.clearInterval(id);
  }, [mode]);

  const handleMouseDown = (e: React.MouseEvent) => {
    // Allow dragging anywhere except on Stop/Cancel buttons.
    if ((e.target as HTMLElement).closest("button")) return;
    if (e.button !== 0) return;
    void getCurrentWindow().startDragging();
  };

  if (style === "none") return null;

  return (
    <div
      onMouseDown={handleMouseDown}
      className="flex h-screen w-screen cursor-grab items-center justify-center bg-transparent active:cursor-grabbing"
      title="Drag to move overlay"
    >
      <OverlayRenderer
        style={style}
        mode={mode}
        label={label}
        elapsed={elapsed}
        level={level}
        committed={partial.committed}
        tentative={partial.tentative}
        language={language}
        onStop={() => void invoke("stop_dictation")}
        onCancel={() => void invoke("cancel_dictation")}
      />
    </div>
  );
}

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <StatusPillApp />
  </React.StrictMode>,
);
