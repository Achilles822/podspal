import { useCallback, useEffect, useRef, useState } from "react";

import { PopupCard } from "../components/PopupCard";
import {
  dismissPopup,
  EVENTS,
  getSettings,
  getSnapshot,
  subscribeEvent,
} from "../lib/tauri";
import { DEFAULT_SETTINGS, type PodsSnapshot } from "../types/pods";

const TICK_MS = 100;

export function PopupView() {
  const [snapshot, setSnapshot] = useState<PodsSnapshot | null>(null);
  const [durationMs, setDurationMs] = useState(DEFAULT_SETTINGS.popupDurationSecs * 1000);
  const [remainingMs, setRemainingMs] = useState(DEFAULT_SETTINGS.popupDurationSecs * 1000);
  const [renderKey, setRenderKey] = useState(0);
  const pausedRef = useRef(false);
  const dismissedRef = useRef(false);

  const handleDismiss = useCallback(() => {
    if (dismissedRef.current) return;
    dismissedRef.current = true;
    void dismissPopup();
  }, []);

  const resetCountdown = useCallback((totalMs: number) => {
    dismissedRef.current = false;
    pausedRef.current = false;
    setDurationMs(totalMs);
    setRemainingMs(totalMs);
    setRenderKey((k) => k + 1);
  }, []);

  useEffect(() => {
    let mounted = true;

    async function bootstrap() {
      const [initialSnap, settings] = await Promise.all([
        getSnapshot(),
        getSettings(),
      ]);
      if (!mounted) return;
      if (initialSnap) setSnapshot(initialSnap);
      const total = settings.popupDurationSecs * 1000;
      setDurationMs(total);
      setRemainingMs(total);
    }

    bootstrap();

    const unlisteners: Array<() => void> = [];

    subscribeEvent<PodsSnapshot | null>(EVENTS.STATE_UPDATED, (next) => {
      if (next) {
        setSnapshot(next);
      }
    }).then((fn) => unlisteners.push(fn));

    subscribeEvent<PodsSnapshot>(EVENTS.POPUP_TRIGGER, async (next) => {
      setSnapshot(next);
      const latestSettings = await getSettings();
      resetCountdown(latestSettings.popupDurationSecs * 1000);
    }).then((fn) => unlisteners.push(fn));

    return () => {
      mounted = false;
      unlisteners.forEach((fn) => fn());
    };
  }, [resetCountdown]);

  useEffect(() => {
    if (!snapshot) return;

    const timer = window.setInterval(() => {
      if (pausedRef.current || dismissedRef.current) return;
      setRemainingMs((prev) => {
        const next = prev - TICK_MS;
        if (next <= 0) {
          handleDismiss();
          return 0;
        }
        return next;
      });
    }, TICK_MS);

    return () => window.clearInterval(timer);
  }, [snapshot, renderKey, handleDismiss]);

  if (!snapshot) {
    return null;
  }

  return (
    <div key={renderKey} className="popup-root">
      <PopupCard
        snapshot={snapshot}
        progressRatio={durationMs > 0 ? remainingMs / durationMs : 0}
        onDismiss={handleDismiss}
        onMouseEnter={() => {
          pausedRef.current = true;
        }}
        onMouseLeave={() => {
          pausedRef.current = false;
        }}
      />
    </div>
  );
}
