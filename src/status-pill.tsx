import React, { useCallback, useEffect, useRef, useState } from "react";
import ReactDOM from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import OverlayRenderer, { type OverlayMode } from "./overlays/OverlayRenderer";
import {
  OVERLAY_MAX_HEIGHT,
  OVERLAY_MAX_WIDTH,
  getOverlayMeta,
} from "./overlays/catalog";
import type { OverlayStyle } from "./types";
import "./index.css";

interface PillEvent {
  mode: OverlayMode;
  label: string;
}

interface OverlayConfigEvent {
  style: OverlayStyle;
  language: string;
  showOverlayText?: boolean;
  secondaryLanguage?: string | null;
}

interface DragState {
  pointerId: number;
  grabX: number;
  grabY: number;
  lastPos: [number, number] | null;
  moved: boolean;
  inFlight: boolean;
  fallbackNative: boolean;
}

function StatusPillApp() {
  const [style, setStyle] = useState<OverlayStyle>("mono_titanium_pill");
  const [language, setLanguage] = useState("en");
  const [secondaryLanguage, setSecondaryLanguage] = useState<string | null>(
    null,
  );
  const [showOverlayText, setShowOverlayText] = useState(true);
  const [mode, setMode] = useState<OverlayMode>("idle");
  const [label, setLabel] = useState("Ready");
  const [elapsed, setElapsed] = useState(0);
  const [level, setLevel] = useState(0);
  const [partial, setPartial] = useState({ committed: "", tentative: "" });

  const contentRef = useRef<HTMLDivElement | null>(null);
  const saveTimerRef = useRef<number | null>(null);
  const lastSizeRef = useRef<{ w: number; h: number }>({ w: 0, h: 0 });
  const lastRegionRef = useRef<string>("");
  const dragRef = useRef<DragState | null>(null);

  const syncGeometry = useCallback(() => {
    if (style === "none") {
      if (lastRegionRef.current !== "0,0,0,0") {
        lastRegionRef.current = "0,0,0,0";
        void invoke("set_overlay_input_region", { rect: [0, 0, 0, 0] }).catch(
          () => {},
        );
      }
      return;
    }

    const wrap = contentRef.current;
    if (!wrap) return;

    const meta = getOverlayMeta(style);
    const wrapRect = wrap.getBoundingClientRect();
    const targetW = Math.min(
      OVERLAY_MAX_WIDTH,
      Math.max(meta.width, Math.ceil(wrapRect.width)),
    );
    const targetH = Math.min(
      OVERLAY_MAX_HEIGHT,
      Math.max(meta.height, Math.ceil(wrapRect.height)),
    );

    if (
      targetW !== lastSizeRef.current.w ||
      targetH !== lastSizeRef.current.h
    ) {
      lastSizeRef.current = { w: targetW, h: targetH };
      void invoke("resize_overlay", { width: targetW, height: targetH }).catch(
        () => {},
      );
    }

    const card = wrap.querySelector<HTMLElement>("[data-overlay-card]");
    if (card) {
      const r = card.getBoundingClientRect();
      const x = Math.max(0, Math.floor(r.left));
      const y = Math.max(0, Math.floor(r.top));
      const w = Math.max(1, Math.ceil(r.width));
      const h = Math.max(1, Math.ceil(r.height));
      const key = `${x},${y},${w},${h}`;
      if (key !== lastRegionRef.current) {
        lastRegionRef.current = key;
        void invoke("set_overlay_input_region", { rect: [x, y, w, h] }).catch(
          () => {},
        );
      }
    }
  }, [style]);

  useEffect(() => {
    const win = getCurrentWindow();
    const unlisteners: Array<() => void> = [];

    const applyConfig = (cfg: OverlayConfigEvent) => {
      setStyle(cfg.style);
      setLanguage(cfg.language);
      setShowOverlayText(cfg.showOverlayText ?? true);
      setSecondaryLanguage(cfg.secondaryLanguage ?? null);
      // Reset cached size/region so the new style syncs cleanly.
      lastSizeRef.current = { w: 0, h: 0 };
      lastRegionRef.current = "";
    };

    const init = async () => {
      try {
        const cfg = await invoke<OverlayConfigEvent>("get_overlay_config");
        applyConfig(cfg);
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
          applyConfig(e.payload);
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
          if (dragRef.current) return;
          if (saveTimerRef.current) window.clearTimeout(saveTimerRef.current);
          saveTimerRef.current = window.setTimeout(() => {
            void invoke("save_overlay_position", {
              x: payload.x,
              y: payload.y,
            }).catch(() => {});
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

  useEffect(() => {
    const raf = window.requestAnimationFrame(syncGeometry);
    const wrap = contentRef.current;
    if (!wrap || typeof ResizeObserver === "undefined") {
      return () => window.cancelAnimationFrame(raf);
    }
    const ro = new ResizeObserver(() => syncGeometry());
    ro.observe(wrap);
    const onWinResize = () => syncGeometry();
    window.addEventListener("resize", onWinResize);
    return () => {
      window.cancelAnimationFrame(raf);
      window.removeEventListener("resize", onWinResize);
      ro.disconnect();
    };
  }, [syncGeometry, style, mode, label, partial, showOverlayText]);

  useEffect(() => {
    const onPointerMove = (e: PointerEvent) => {
      const drag = dragRef.current;
      if (!drag || drag.fallbackNative || e.pointerId !== drag.pointerId) return;
      if (drag.inFlight) return;

      const dx = Math.round(e.clientX - drag.grabX);
      const dy = Math.round(e.clientY - drag.grabY);
      if (dx === 0 && dy === 0) return;

      drag.moved = true;
      drag.inFlight = true;

      void invoke<[number, number]>("move_overlay_by", { dx, dy })
        .then((pos) => {
          if (Array.isArray(pos) && pos.length === 2) {
            drag.lastPos = [pos[0], pos[1]];
          }
          // Wait one animation frame so compositor surface margins settle before sampling the next delta.
          window.requestAnimationFrame(() => {
            drag.inFlight = false;
          });
        })
        .catch(() => {
          drag.inFlight = false;
          drag.fallbackNative = true;
          void getCurrentWindow().startDragging().catch(() => {});
        });
    };

    const finishDrag = (e: PointerEvent) => {
      const drag = dragRef.current;
      if (!drag || e.pointerId !== drag.pointerId) return;
      dragRef.current = null;
      lastRegionRef.current = "";
      window.requestAnimationFrame(syncGeometry);
      if (drag.fallbackNative || !drag.moved || !drag.lastPos) return;
      void invoke("save_overlay_position", {
        x: drag.lastPos[0],
        y: drag.lastPos[1],
      }).catch(() => {});
    };

    window.addEventListener("pointermove", onPointerMove);
    window.addEventListener("pointerup", finishDrag);
    window.addEventListener("pointercancel", finishDrag);
    return () => {
      window.removeEventListener("pointermove", onPointerMove);
      window.removeEventListener("pointerup", finishDrag);
      window.removeEventListener("pointercancel", finishDrag);
    };
  }, [syncGeometry]);

  const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    const target = e.target as HTMLElement | null;
    if (!target || target.closest("button")) return;
    if (!target.closest("[data-overlay-interactive]")) return;

    try {
      e.currentTarget.setPointerCapture(e.pointerId);
    } catch {
      // ignore if capture is unavailable
    }

    // Keep whole window interactive while dragging so fast pointer moves don't drop events.
    lastRegionRef.current = "full";
    void invoke("set_overlay_input_region", { rect: null }).catch(() => {});

    dragRef.current = {
      pointerId: e.pointerId,
      grabX: e.clientX,
      grabY: e.clientY,
      lastPos: null,
      moved: false,
      inFlight: false,
      fallbackNative: false,
    };
  };

  if (style === "none") return null;

  const padBottom = style === "glass_speech_bubble" ? "pb-[30px]" : "pb-[26px]";

  return (
    <div
      onPointerDown={handlePointerDown}
      className="flex h-screen w-screen items-center justify-center bg-transparent"
    >
      <div
        ref={contentRef}
        className={`inline-flex shrink-0 cursor-grab flex-col items-center justify-center px-[26px] pt-[26px] active:cursor-grabbing ${padBottom}`}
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
          secondaryLanguage={secondaryLanguage}
          showText={showOverlayText}
          onStop={() => void invoke("stop_dictation").catch(() => {})}
          onCancel={() => void invoke("cancel_dictation").catch(() => {})}
        />
      </div>
    </div>
  );
}

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <StatusPillApp />
  </React.StrictMode>,
);
