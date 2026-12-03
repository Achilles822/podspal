import { useCallback, useEffect, useRef, useState } from "react";

import { PopupCard } from "../components/PopupCard";
import {
  connectBluetoothDevice,
  disconnectBluetoothDevice,
  dismissPopup,
  EVENTS,
  getPairedDevices,
  getSettings,
  getSnapshot,
  subscribeEvent,
} from "../lib/tauri";
import {
  DEFAULT_SETTINGS,
  type AppLanguage,
  type AppSettings,
  type PairedAppleDevice,
  type PodsSnapshot,
} from "../types/pods";

const TICK_MS = 100;

export function PopupView() {
  const [snapshot, setSnapshot] = useState<PodsSnapshot | null>(null);
  const [pairedDevices, setPairedDevices] = useState<PairedAppleDevice[]>([]);
  const [language, setLanguage] = useState<AppLanguage>(DEFAULT_SETTINGS.language);
  const [connectionBusy, setConnectionBusy] = useState(false);
  const [durationMs, setDurationMs] = useState(DEFAULT_SETTINGS.popupDurationSecs * 1000);
  const [remainingMs, setRemainingMs] = useState(DEFAULT_SETTINGS.popupDurationSecs * 1000);
  const [renderKey, setRenderKey] = useState(0);
  const pausedRef = useRef(false);
  const busyRef = useRef(false);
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
      const [initialSnap, paired, settings] = await Promise.all([
        getSnapshot(),
        getPairedDevices(),
        getSettings(),
      ]);
      if (!mounted) return;
      if (initialSnap) setSnapshot(initialSnap);
      setPairedDevices(paired);
      setLanguage(settings.language ?? DEFAULT_SETTINGS.language);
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

    subscribeEvent<PairedAppleDevice[]>(EVENTS.PAIRED_UPDATED, (list) => {
      setPairedDevices(list);
    }).then((fn) => unlisteners.push(fn));

    subscribeEvent<AppSettings>(EVENTS.SETTINGS_UPDATED, (next) => {
      setLanguage(next.language ?? DEFAULT_SETTINGS.language);
    }).then((fn) => unlisteners.push(fn));

    subscribeEvent<PodsSnapshot>(EVENTS.POPUP_TRIGGER, async (next) => {
      setSnapshot(next);
      const [latestSettings, latestPaired] = await Promise.all([
        getSettings(),
        getPairedDevices(),
      ]);
      setPairedDevices(latestPaired);
      setLanguage(latestSettings.language ?? DEFAULT_SETTINGS.language);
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
      if (pausedRef.current || busyRef.current || dismissedRef.current) return;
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

  const matchedDevice =
    (snapshot.mac
      ? pairedDevices.find((d) => d.mac === snapshot.mac)
      : undefined) ??
    (snapshot.modelId !== 0
      ? pairedDevices.find(
          (d) => d.modelId === snapshot.modelId && d.connected
        ) ?? pairedDevices.find((d) => d.modelId === snapshot.modelId)
      : pairedDevices.find((d) => d.name === snapshot.modelName)) ??
    null;

  async function handleToggleConnect() {
    if (!matchedDevice || busyRef.current) return;
    busyRef.current = true;
    setConnectionBusy(true);
    try {
      const updated = matchedDevice.connected
        ? await disconnectBluetoothDevice(matchedDevice.mac)
        : await connectBluetoothDevice(matchedDevice.mac);
      setPairedDevices(updated);
      // Give the user a moment to see the updated connected state before fading out
      setRemainingMs((prev) => Math.max(prev, 2500));
    } catch {
      // Keep popup visible briefly if connection attempt fails
      setRemainingMs((prev) => Math.max(prev, 2500));
    } finally {
      busyRef.current = false;
      setConnectionBusy(false);
    }
  }

  return (
    <div key={renderKey} className="popup-root">
      <PopupCard
        snapshot={snapshot}
        language={language}
        progressRatio={durationMs > 0 ? remainingMs / durationMs : 0}
        connected={matchedDevice?.connected ?? false}
        connectionBusy={connectionBusy}
        onToggleConnect={matchedDevice ? () => void handleToggleConnect() : undefined}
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
