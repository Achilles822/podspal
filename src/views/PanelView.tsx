import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { Button, SegmentedControl, Slider, Spinner, Switch } from "glisse";
import pkg from "../../package.json";
import {
  Bluetooth,
  BluetoothOff,
  ChevronLeft,
  ExternalLink,
  Headphones,
  Plus,
  RefreshCw,
  Settings,
  Trash2,
  Volume1,
  Volume2,
  VolumeX,
  X,
} from "lucide-react";

import { BatteryCapsule } from "../components/BatteryCapsule";
import { HeadphoneArtwork } from "../components/HeadphoneArtwork";
import { PodsPalLogo } from "../components/PodsPalLogo";
import { formatRelativeTime, formatRssiLabel } from "../lib/battery";
import { getMessages, LANGUAGE_OPTIONS } from "../lib/i18n";
import {
  connectBluetoothDevice,
  disconnectBluetoothDevice,
  EVENTS,
  getAdapterStatus,
  getAppVersion,
  getPairedDevices,
  getSettings,
  getSnapshot,
  getSystemVolume,
  hidePanelWindow,
  openBluetoothSettings,
  openExternalUrl,
  pairBluetoothDevice,
  refreshBatteryNow,
  resizePanelHeight,
  restartBleWatcher,
  scanPairableDevices,
  setSystemMute,
  setSystemVolume,
  subscribeEvent,
  unpairBluetoothDevice,
  updateSettings,
} from "../lib/tauri";
import {
  DEFAULT_SETTINGS,
  DEFAULT_VOLUME,
  type AdapterStatus,
  type AppLanguage,
  type AppSettings,
  type AudioVolumeState,
  type DiscoveredDevice,
  type PairedAppleDevice,
  type PodsSnapshot,
  type PopupPosition,
} from "../types/pods";

type PanelRoute = "home" | "devices" | "settings";

interface PanelTransitionEvent {
  phase: "opening" | "closing";
  seq: number;
}

// Vertical padding (14 top + 16 bottom) + gap (10) + 4px safety slack inside .panel-inner
const PANEL_VERTICAL_PADDING_AND_GAP = 44;
const MIN_SHELL_HEIGHT = 180;
const MAX_SHELL_HEIGHT = 580;
const VOLUME_STEP = 2;
const GITHUB_REPO_URL = "https://github.com/Achilles822/podspal";
const GITHUB_REPO_DISPLAY = "github.com/Achilles822/podspal";

function rssiToPreset(rssi: number): string {
  if (rssi >= -60) return "-55";
  if (rssi >= -70) return "-65";
  return "-75";
}

function toErrorMessage(err: unknown, fallback: string): string {
  if (typeof err === "string") return err;
  if (err instanceof Error) return err.message;
  return fallback;
}

export function PanelView() {
  const [route, setRoute] = useState<PanelRoute>("home");
  const [snapshot, setSnapshot] = useState<PodsSnapshot | null>(null);
  const [pairedDevices, setPairedDevices] = useState<PairedAppleDevice[]>([]);
  const [adapterStatus, setAdapterStatus] = useState<AdapterStatus>({
    status: "active",
  });
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [volume, setVolume] = useState<AudioVolumeState>(DEFAULT_VOLUME);
  const [appVersion, setAppVersion] = useState(pkg.version);
  const [nowMs, setNowMs] = useState(() => Date.now());
  const [panelClosing, setPanelClosing] = useState(false);

  const volumeInteractingUntilRef = useRef(0);
  const pendingVolumeRef = useRef<number | null>(null);
  const volumeSyncInFlightRef = useRef(false);
  const volumeRef = useRef(volume);
  const routeRef = useRef(route);
  const panelClosingRef = useRef(panelClosing);
  const viewportRef = useRef<HTMLDivElement | null>(null);
  const shellRef = useRef<HTMLDivElement | null>(null);
  volumeRef.current = volume;
  routeRef.current = route;
  panelClosingRef.current = panelClosing;

  // Device management states
  const [busyAction, setBusyAction] = useState<{
    mac: string;
    kind: "connect" | "unpair";
  } | null>(null);
  const [confirmUnpairMac, setConfirmUnpairMac] = useState<string | null>(null);
  const [pairingOpen, setPairingOpen] = useState(false);
  const [scanning, setScanning] = useState(false);
  const [discovered, setDiscovered] = useState<DiscoveredDevice[]>([]);
  const [pairingId, setPairingId] = useState<string | null>(null);
  const [refreshingBattery, setRefreshingBattery] = useState(false);
  const [feedback, setFeedback] = useState<{
    text: string;
    isError?: boolean;
  } | null>(null);

  // Keep native Acrylic window bounds fitted tightly to full card height with zero scroll clipping
  const headerRef = useRef<HTMLDivElement | null>(null);
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const measureRef = useRef<HTMLDivElement | null>(null);
  const lastRequestedHeightRef = useRef<number | null>(null);

  const syncShellHeight = useCallback((force = false) => {
    const el = measureRef.current;
    if (!el) return;
    const headerHeight = Math.ceil(
      headerRef.current?.getBoundingClientRect().height ?? 28
    );
    const contentHeight = Math.max(
      Math.ceil(el.scrollHeight),
      Math.ceil(el.getBoundingClientRect().height)
    );
    if (contentHeight <= 0) return;

    let target = headerHeight + contentHeight + PANEL_VERTICAL_PADDING_AND_GAP;

    // Self-correct against any residual scroll overflow inside .panel-scroll
    const scrollEl = scrollRef.current;
    if (scrollEl && scrollEl.clientHeight > 0) {
      const overflow = Math.ceil(scrollEl.scrollHeight - scrollEl.clientHeight);
      if (overflow > 0) {
        target = Math.max(target, Math.ceil(window.innerHeight) + overflow + 2);
      }
    }

    target = Math.min(MAX_SHELL_HEIGHT, Math.max(MIN_SHELL_HEIGHT, target));

    if (
      force ||
      lastRequestedHeightRef.current === null ||
      Math.abs(lastRequestedHeightRef.current - target) >= 1
    ) {
      lastRequestedHeightRef.current = target;
      void resizePanelHeight(target);
    }
  }, []);

  useLayoutEffect(() => {
    syncShellHeight();
    const rafId = window.requestAnimationFrame(() => syncShellHeight());
    const el = measureRef.current;
    if (!el || typeof ResizeObserver === "undefined") {
      return () => window.cancelAnimationFrame(rafId);
    }
    const observer = new ResizeObserver(() => syncShellHeight());
    observer.observe(el);
    if (headerRef.current) {
      observer.observe(headerRef.current);
    }
    return () => {
      window.cancelAnimationFrame(rafId);
      observer.disconnect();
    };
  }, [
    syncShellHeight,
    route,
    snapshot,
    pairedDevices.length,
    pairingOpen,
    scanning,
    discovered.length,
    feedback,
    adapterStatus.status,
    settings.language,
  ]);

  const lang: AppLanguage = settings.language ?? DEFAULT_SETTINGS.language;
  const t = getMessages(lang);

  useEffect(() => {
    document.documentElement.lang = lang;
  }, [lang]);

  const refreshVolume = useCallback(async (force = false) => {
    if (!force && Date.now() < volumeInteractingUntilRef.current) {
      return;
    }
    try {
      const next = await getSystemVolume();
      if (!force && Date.now() < volumeInteractingUntilRef.current) {
        return;
      }
      setVolume(next);
    } catch {
      // Ignore transient audio endpoint errors while switching devices
    }
  }, []);

  useEffect(() => {
    let mounted = true;

    async function bootstrap() {
      const [snap, paired, status, loadedSettings, loadedVolume, version] =
        await Promise.all([
          getSnapshot(),
          getPairedDevices(),
          getAdapterStatus(),
          getSettings(),
          getSystemVolume(),
          getAppVersion(),
        ]);
      if (!mounted) return;
      setSnapshot(snap);
      setPairedDevices(paired);
      setAdapterStatus(status);
      setSettings({ ...DEFAULT_SETTINGS, ...loadedSettings });
      setVolume(loadedVolume);
      setAppVersion(version);
    }

    bootstrap();

    const unlisteners: Array<() => void> = [];

    subscribeEvent<PodsSnapshot | null>(EVENTS.STATE_UPDATED, (next) => {
      setSnapshot(next);
      setNowMs(Date.now());
      void refreshVolume();
    }).then((fn) => unlisteners.push(fn));

    subscribeEvent<PairedAppleDevice[]>(EVENTS.PAIRED_UPDATED, (list) => {
      setPairedDevices(list);
      void refreshVolume();
    }).then((fn) => unlisteners.push(fn));

    subscribeEvent<AdapterStatus>(EVENTS.ADAPTER_STATUS, (next) => {
      setAdapterStatus(next);
    }).then((fn) => unlisteners.push(fn));

    subscribeEvent<AppSettings>(EVENTS.SETTINGS_UPDATED, (next) => {
      setSettings({ ...DEFAULT_SETTINGS, ...next });
    }).then((fn) => unlisteners.push(fn));

    const focusPanelDom = () => {
      window.focus();
      viewportRef.current?.focus({ preventScroll: true });
    };

    subscribeEvent<PanelTransitionEvent>(EVENTS.PANEL_TRANSITION, (ev) => {
      if (!mounted) return;
      if (ev.phase === "opening") {
        setPanelClosing(false);
        focusPanelDom();
        window.requestAnimationFrame(() => focusPanelDom());
        void refreshVolume(true);
        void Promise.all([getSnapshot(), getAdapterStatus()])
          .then(([latestSnap, latestStatus]) => {
            if (!mounted) return;
            setSnapshot(latestSnap);
            setAdapterStatus(latestStatus);
            setNowMs(Date.now());
          })
          .catch(() => {});
        syncShellHeight(true);
      } else if (ev.phase === "closing") {
        setPanelClosing(true);
      }
    }).then((fn) => unlisteners.push(fn));

    const handleWindowFocus = () => {
      focusPanelDom();
      void refreshVolume(true);
      void Promise.all([getSnapshot(), getAdapterStatus()])
        .then(([latestSnap, latestStatus]) => {
          if (!mounted) return;
          setSnapshot(latestSnap);
          setAdapterStatus(latestStatus);
          setNowMs(Date.now());
        })
        .catch(() => {
          // Ignore transient IPC errors while window activates
        });
      syncShellHeight(true);
    };
    const handleWindowResize = () => {
      syncShellHeight();
    };
    window.addEventListener("focus", handleWindowFocus);
    window.addEventListener("resize", handleWindowResize);

    const clock = window.setInterval(() => setNowMs(Date.now()), 5000);

    return () => {
      mounted = false;
      window.removeEventListener("focus", handleWindowFocus);
      window.removeEventListener("resize", handleWindowResize);
      window.clearInterval(clock);
      unlisteners.forEach((fn) => fn());
    };
  }, [refreshVolume, syncShellHeight]);

  useEffect(() => {
    if (route !== "home" || panelClosing) return;
    const poll = window.setInterval(() => {
      void refreshVolume();
    }, 2000);
    return () => window.clearInterval(poll);
  }, [route, panelClosing, refreshVolume]);

  useEffect(() => {
    if (!feedback) return;
    const timer = window.setTimeout(() => setFeedback(null), 4000);
    return () => window.clearTimeout(timer);
  }, [feedback]);

  async function flushVolumeQueue() {
    if (volumeSyncInFlightRef.current) return;
    volumeSyncInFlightRef.current = true;
    try {
      while (pendingVolumeRef.current !== null) {
        const target = pendingVolumeRef.current;
        pendingVolumeRef.current = null;
        try {
          const updated = await setSystemVolume(target);
          if (pendingVolumeRef.current === null) {
            setVolume(updated);
          }
        } catch {
          // Keep responsive slider state if endpoint is momentarily busy
        }
      }
    } finally {
      volumeSyncInFlightRef.current = false;
    }
  }

  const handleVolumeChange = useCallback((nextVal: number) => {
    const clamped = Math.max(0, Math.min(100, Math.round(nextVal)));
    volumeInteractingUntilRef.current = Date.now() + 800;
    setVolume((prev) => ({
      ...prev,
      level: clamped,
      muted: clamped > 0 ? false : prev.muted,
    }));
    pendingVolumeRef.current = clamped;
    void flushVolumeQueue();
  }, []);

  useEffect(() => {
    const stepVolume = (delta: number) => {
      const current = volumeRef.current;
      if (!current.available) return;
      const base = current.muted ? 0 : current.level;
      handleVolumeChange(base + delta);
    };

    const handleWheel = (e: WheelEvent) => {
      if (
        routeRef.current !== "home" ||
        document.hidden ||
        panelClosingRef.current
      ) {
        return;
      }
      if (e.deltaY === 0 || e.ctrlKey || e.metaKey) return;
      if (!volumeRef.current.available) return;
      e.preventDefault();
      stepVolume(e.deltaY < 0 ? VOLUME_STEP : -VOLUME_STEP);
    };

    const handleKeyDown = (e: KeyboardEvent) => {
      if (document.hidden || panelClosingRef.current) return;
      if (e.key === "Escape") {
        e.preventDefault();
        void hidePanelWindow();
        return;
      }
      if (routeRef.current !== "home") return;
      if (e.key !== "ArrowUp" && e.key !== "ArrowDown") return;
      if (e.altKey || e.ctrlKey || e.metaKey) return;
      const target = e.target as HTMLElement | null;
      if (
        target &&
        (target.tagName === "INPUT" ||
          target.tagName === "TEXTAREA" ||
          target.tagName === "SELECT" ||
          target.isContentEditable)
      ) {
        // Allow native range input typing/editing except when it's our volume slider itself
        if (target.getAttribute("role") !== "slider") {
          return;
        }
      }
      if (!volumeRef.current.available) return;
      e.preventDefault();
      stepVolume(e.key === "ArrowUp" ? VOLUME_STEP : -VOLUME_STEP);
    };

    window.addEventListener("wheel", handleWheel, { passive: false });
    window.addEventListener("keydown", handleKeyDown);
    return () => {
      window.removeEventListener("wheel", handleWheel);
      window.removeEventListener("keydown", handleKeyDown);
    };
  }, [handleVolumeChange]);

  async function handleToggleMute() {
    if (!volume.available) return;
    const nextMuted = !volume.muted;
    volumeInteractingUntilRef.current = Date.now() + 800;
    setVolume((prev) => ({ ...prev, muted: nextMuted }));
    try {
      const updated = await setSystemMute(nextMuted);
      setVolume(updated);
    } catch {
      void refreshVolume(true);
    }
  }

  async function patchSettings(partial: Partial<AppSettings>) {
    const optimistic: AppSettings = { ...settings, ...partial };
    setSettings(optimistic);
    try {
      const saved = await updateSettings(optimistic);
      setSettings(saved);
    } catch {
      // Keep UI responsive even if backend rejects out-of-range input
    }
  }

  async function handleRetryBluetooth() {
    const status = await restartBleWatcher();
    setAdapterStatus(status);
  }

  async function handleRefreshBattery() {
    if (refreshingBattery) return;
    setRefreshingBattery(true);
    try {
      const updated = await refreshBatteryNow();
      const [latestSnap, latestStatus] = await Promise.all([
        getSnapshot(),
        getAdapterStatus(),
      ]);
      setPairedDevices(updated);
      setAdapterStatus(latestStatus);
      if (latestSnap) {
        setSnapshot(latestSnap);
        setNowMs(Date.now());
      }
    } finally {
      window.setTimeout(() => setRefreshingBattery(false), 1200);
    }
  }

  async function handleToggleConnection(device: PairedAppleDevice) {
    setBusyAction({ mac: device.mac, kind: "connect" });
    setConfirmUnpairMac(null);
    setFeedback(null);
    try {
      const updated = device.connected
        ? await disconnectBluetoothDevice(device.mac)
        : await connectBluetoothDevice(device.mac);
      setPairedDevices(updated);
      const after = updated.find((d) => d.mac === device.mac);
      setFeedback({
        text: device.connected
          ? t.feedbackDisconnected(device.name)
          : after?.connected
            ? t.feedbackConnected(device.name)
            : t.feedbackConnecting(device.name),
      });
    } catch (err) {
      setFeedback({ text: toErrorMessage(err, t.genericError), isError: true });
    } finally {
      setBusyAction(null);
    }
  }

  async function handleUnpair(device: PairedAppleDevice) {
    if (confirmUnpairMac !== device.mac) {
      setConfirmUnpairMac(device.mac);
      return;
    }
    setBusyAction({ mac: device.mac, kind: "unpair" });
    setConfirmUnpairMac(null);
    setFeedback(null);
    try {
      const updated = await unpairBluetoothDevice(device.mac);
      setPairedDevices(updated);
      const stillExists = updated.some(
        (d) => d.mac.toUpperCase() === device.mac.toUpperCase()
      );
      if (stillExists) {
        setFeedback({
          text: t.feedbackUnpairIncomplete(device.name),
          isError: true,
        });
      } else {
        setFeedback({ text: t.feedbackUnpaired(device.name) });
      }
    } catch (err) {
      setFeedback({ text: toErrorMessage(err, t.genericError), isError: true });
    } finally {
      setBusyAction(null);
    }
  }

  async function handleStartScan() {
    setPairingOpen(true);
    setScanning(true);
    setFeedback(null);
    try {
      const found = await scanPairableDevices();
      setDiscovered(found);
    } catch (err) {
      setFeedback({ text: toErrorMessage(err, t.genericError), isError: true });
    } finally {
      setScanning(false);
    }
  }

  async function handlePair(item: DiscoveredDevice) {
    setPairingId(item.id);
    setFeedback(null);
    try {
      const updated = await pairBluetoothDevice(item.id);
      setPairedDevices(updated);
      setPairingOpen(false);
      setDiscovered([]);
      setRoute("home");
      setFeedback({ text: t.feedbackPaired(item.name) });
      const latestSnap = await getSnapshot();
      if (latestSnap) {
        setSnapshot(latestSnap);
        setNowMs(Date.now());
      }
      void refreshVolume(true);
    } catch (err) {
      setFeedback({ text: toErrorMessage(err, t.genericError), isError: true });
    } finally {
      setPairingId(null);
    }
  }

  function handleGoToPair() {
    setRoute("devices");
    void handleStartScan();
  }

  const isLockedToCurrent =
    snapshot !== null &&
    snapshot.modelId !== 0 &&
    settings.lockedModelId === snapshot.modelId;

  const connectedPaired = pairedDevices.find((d) => d.connected) ?? null;
  const primaryPaired = connectedPaired ?? pairedDevices[0] ?? null;

  const activePaired = snapshot
    ? (snapshot.mac
        ? pairedDevices.find((d) => d.mac === snapshot.mac)
        : undefined) ??
      (snapshot.modelId !== 0
        ? pairedDevices.find(
            (d) => d.modelId === snapshot.modelId && d.connected
          ) ?? pairedDevices.find((d) => d.modelId === snapshot.modelId)
        : pairedDevices.find((d) => d.name === snapshot.modelName)) ??
      primaryPaired
    : primaryPaired;

  const pairedAppleCount = pairedDevices.filter((d) => d.isApple).length;

  const statusText =
    adapterStatus.status === "active"
      ? t.statusActive
      : adapterStatus.status === "bluetooth-off"
        ? t.statusBluetoothOff
        : adapterStatus.status === "unavailable"
          ? t.statusUnavailable
          : t.statusError;

  const pageTitle =
    route === "devices"
      ? t.devicesTitle
      : route === "settings"
        ? t.settingsTitle
        : t.appName;

  const positionOptions = [
    { value: "bottom-center", label: t.positionBottomCenter },
    { value: "bottom-right", label: t.positionBottomRight },
  ];

  const rssiPresets = [
    { value: "-55", label: t.proximityClose },
    { value: "-65", label: t.proximityBalanced },
    { value: "-75", label: t.proximityFar },
  ];

  return (
    <div ref={viewportRef} tabIndex={-1} className="panel-viewport">
      <div
        ref={shellRef}
        className={`window-shell panel-shell ${panelClosing ? "is-closing" : ""}`}
      >
        <div
          className="ambient-orb"
          style={{
            background: `radial-gradient(circle at 18% 12%, ${
              snapshot?.accentHex ?? "#5AC8FA"
            }77 0%, transparent 52%), radial-gradient(circle at 86% 88%, #0A84FF44 0%, transparent 50%)`,
          }}
        />

        <div className="glass-surface">
          <div className="panel-inner">
            {/* Compact Header with top-right Device + Settings + Close icons */}
            <div ref={headerRef} className="panel-header">
              <div className="brand-row">
                {route === "home" ? (
                  <>
                    <div className="brand-mark">
                      <PodsPalLogo size={26} />
                    </div>
                    <span className="brand-title">PodsPal</span>
                    <span className="status-pill">
                      {adapterStatus.status === "active" ? (
                        <Bluetooth size={10} color="#0A84FF" />
                      ) : (
                        <BluetoothOff size={10} color="#FF453A" />
                      )}
                      {statusText}
                    </span>
                  </>
                ) : (
                  <>
                    <Button
                      variant="glass"
                      size="sm"
                      icon={<ChevronLeft size={14} />}
                      aria-label={t.back}
                      onClick={() => {
                        setRoute("home");
                        setConfirmUnpairMac(null);
                      }}
                    />
                    <span className="brand-title">{pageTitle}</span>
                  </>
                )}
              </div>

              <div className="header-actions">
                <Button
                  variant={route === "devices" ? "filled" : "glass"}
                  size="sm"
                  icon={<Headphones size={13} />}
                  aria-label={t.devicesTitle}
                  onClick={() => {
                    setRoute((prev) => (prev === "devices" ? "home" : "devices"));
                    setConfirmUnpairMac(null);
                  }}
                />
                <Button
                  variant={route === "settings" ? "filled" : "glass"}
                  size="sm"
                  icon={<Settings size={13} />}
                  aria-label={t.settingsTitle}
                  onClick={() => {
                    setRoute((prev) => (prev === "settings" ? "home" : "settings"));
                    setConfirmUnpairMac(null);
                  }}
                />
                <Button
                  variant="glass"
                  size="sm"
                  icon={<X size={13} />}
                  aria-label={t.closePanel}
                  onClick={() => void hidePanelWindow()}
                />
              </div>
            </div>

            <div ref={scrollRef} className="panel-scroll">
              <div ref={measureRef} className="panel-measure">
                {adapterStatus.status !== "active" && (
                  <div className="alert-banner">
                    <span>
                      {adapterStatus.status === "bluetooth-off"
                        ? t.alertBluetoothOff
                        : adapterStatus.status === "error"
                          ? adapterStatus.message
                          : t.alertUnavailable}
                    </span>
                    <Button
                      variant="glass"
                      size="sm"
                      icon={<RefreshCw size={12} />}
                      aria-label={t.retryBluetooth}
                      onClick={() => void handleRetryBluetooth()}
                    />
                  </div>
                )}

                {feedback && (
                  <div className={`feedback-banner ${feedback.isError ? "error" : ""}`}>
                    <span>{feedback.text}</span>
                    <Button
                      variant="glass"
                      size="sm"
                      icon={<X size={11} />}
                      aria-label={t.closeNotice}
                      onClick={() => setFeedback(null)}
                    />
                  </div>
                )}

                {/* Route 1: Home */}
                {route === "home" && (
                  <div key="home" className="page-stage">
                    <div className="device-card">
                      {pairedDevices.length === 0 ? (
                        <div className="empty-state">
                          <div className="empty-icon">
                            <Headphones size={21} />
                          </div>
                          <div className="empty-title">{t.noPairedTitle}</div>
                          <div className="empty-subtitle">{t.noPairedSubtitle}</div>
                          <div className="empty-actions">
                            <Button
                              variant="filled"
                              size="sm"
                              icon={<Plus size={13} />}
                              onClick={handleGoToPair}
                            >
                              {t.goToPair}
                            </Button>
                          </div>
                        </div>
                      ) : snapshot ? (
                        <>
                          <div className="device-card-top">
                            <div className="popup-title-group">
                              <span className={`live-dot ${snapshot.isLive ? "" : "stale"}`} />
                              <span className="popup-title">{snapshot.modelName}</span>
                            </div>
                            <div className="popup-header-actions">
                              {activePaired?.connected && (
                                <Button
                                  variant="glass"
                                  size="sm"
                                  icon={<RefreshCw size={12} />}
                                  aria-label={t.refreshBattery}
                                  loading={refreshingBattery}
                                  onClick={() => void handleRefreshBattery()}
                                />
                              )}
                              {activePaired && (
                                <Button
                                  variant="glass"
                                  size="sm"
                                  loading={
                                    busyAction?.mac === activePaired.mac &&
                                    busyAction.kind === "connect"
                                  }
                                  onClick={() => void handleToggleConnection(activePaired)}
                                >
                                  {activePaired.connected ? t.disconnect : t.connect}
                                </Button>
                              )}
                            </div>
                          </div>

                          <div className="artwork-stage" style={{ height: 64 }}>
                            <HeadphoneArtwork
                              category={snapshot.category}
                              accentHex={snapshot.accentHex}
                              compact
                            />
                          </div>

                          {snapshot.isSingleUnit ? (
                            <div className="capsules-grid single">
                              <BatteryCapsule
                                label={t.headphoneBattery}
                                badge="🎧"
                                reading={snapshot.left}
                                language={lang}
                              />
                            </div>
                          ) : (
                            <div className="capsules-grid">
                              <BatteryCapsule
                                label={t.leftEar}
                                badge="L"
                                reading={snapshot.left}
                                language={lang}
                              />
                              <BatteryCapsule
                                label={t.rightEar}
                                badge="R"
                                reading={snapshot.right}
                                language={lang}
                              />
                              <BatteryCapsule
                                label={t.chargingCase}
                                badge={t.caseBadge}
                                reading={snapshot.case}
                                cached={Boolean(snapshot.caseCached)}
                                language={lang}
                              />
                            </div>
                          )}

                          <div className="device-meta-line">
                            <span>
                              {snapshot.rssi === 0
                                ? t.bluetoothConnected
                                : formatRssiLabel(snapshot.rssi, lang)}
                            </span>
                            <span>
                              {formatRelativeTime(snapshot.lastSeenMs, nowMs, lang)}
                            </span>
                          </div>
                        </>
                      ) : connectedPaired ? (
                        <>
                          <div className="device-card-top">
                            <div className="popup-title-group">
                              <span className="live-dot" />
                              <span className="popup-title">{connectedPaired.name}</span>
                            </div>
                            <div className="popup-header-actions">
                              <Button
                                variant="glass"
                                size="sm"
                                icon={<RefreshCw size={12} />}
                                aria-label={t.refreshBattery}
                                loading={refreshingBattery}
                                onClick={() => void handleRefreshBattery()}
                              />
                              <Button
                                variant="glass"
                                size="sm"
                                loading={
                                  busyAction?.mac === connectedPaired.mac &&
                                  busyAction.kind === "connect"
                                }
                                onClick={() => void handleToggleConnection(connectedPaired)}
                              >
                                {t.disconnect}
                              </Button>
                            </div>
                          </div>

                          <div className="artwork-stage" style={{ height: 64 }}>
                            <HeadphoneArtwork
                              category={connectedPaired.category}
                              accentHex="#5AC8FA"
                              compact
                            />
                          </div>

                          {connectedPaired.batteryLevel !== null ? (
                            <div className="capsules-grid single">
                              <BatteryCapsule
                                label={t.headphoneBattery}
                                badge="🎧"
                                reading={{
                                  level: connectedPaired.batteryLevel,
                                  charging: false,
                                }}
                                language={lang}
                              />
                            </div>
                          ) : (
                            <div className="connected-sync-hint">
                              {t.connectedSyncHint}
                            </div>
                          )}

                          <div className="device-meta-line">
                            <span>{t.bluetoothConnected}</span>
                            <span>
                              {connectedPaired.isApple ? t.bleBatterySyncing : t.ready}
                            </span>
                          </div>
                        </>
                      ) : (
                        <div className="empty-state">
                          <div className="empty-icon">
                            <Headphones size={20} />
                          </div>
                          <div className="empty-title">{t.notNearbyTitle}</div>
                          <div className="empty-subtitle">
                            {primaryPaired
                              ? primaryPaired.isApple
                                ? t.notNearbyBoundApple(primaryPaired.name)
                                : t.notNearbyBoundGeneric(primaryPaired.name)
                              : t.notNearbyFallback}
                          </div>
                          {primaryPaired && (
                            <div className="empty-actions">
                              <Button
                                variant="filled"
                                size="sm"
                                loading={
                                  busyAction?.mac === primaryPaired.mac &&
                                  busyAction.kind === "connect"
                                }
                                onClick={() => void handleToggleConnection(primaryPaired)}
                              >
                                {t.tryConnect}
                              </Button>
                              <Button
                                variant="glass"
                                size="sm"
                                onClick={() => setRoute("devices")}
                              >
                                {t.manageDevices}
                              </Button>
                            </div>
                          )}
                        </div>
                      )}
                    </div>

                    <div className="volume-card">
                      <div className="volume-row">
                        <Button
                          variant="glass"
                          size="sm"
                          disabled={!volume.available}
                          icon={
                            !volume.available || volume.muted || volume.level === 0 ? (
                              <VolumeX size={14} />
                            ) : volume.level < 50 ? (
                              <Volume1 size={14} />
                            ) : (
                              <Volume2 size={14} />
                            )
                          }
                          aria-label={volume.muted ? t.unmuteVolume : t.muteVolume}
                          title={volume.muted ? t.unmuteVolume : t.muteVolume}
                          onClick={() => void handleToggleMute()}
                        />
                        <div className="volume-slider-wrap">
                          <Slider
                            aria-label={t.volumeLabel}
                            min={0}
                            max={100}
                            step={1}
                            disabled={!volume.available}
                            value={volume.muted ? 0 : volume.level}
                            onPointerDown={() => {
                              volumeInteractingUntilRef.current = Date.now() + 1200;
                            }}
                            onValueChange={handleVolumeChange}
                          />
                        </div>
                        <span
                          className="volume-value"
                          title={!volume.available ? t.volumeUnavailable : undefined}
                        >
                          {volume.available ? `${volume.muted ? 0 : volume.level}%` : "--"}
                        </span>
                      </div>
                    </div>
                  </div>
                )}

                {/* Route 2: Device Management */}
                {route === "devices" && (
                  <div key="devices" className="page-stage">
                    <div className="settings-card">
                      <div className="device-section-header">
                        <span className="section-heading">{t.pairedHeadphones}</span>
                        <Button
                          variant="glass"
                          size="sm"
                          icon={<Plus size={12} />}
                          onClick={() => {
                            if (pairingOpen) {
                              setPairingOpen(false);
                            } else {
                              void handleStartScan();
                            }
                          }}
                        >
                          {pairingOpen ? t.hideScan : t.pairNewHeadphones}
                        </Button>
                      </div>

                      {pairedDevices.length > 0 ? (
                        <div className="device-list">
                          {pairedDevices.map((dev) => {
                            const isConnecting =
                              busyAction?.mac === dev.mac &&
                              busyAction.kind === "connect";
                            const isUnpairing =
                              busyAction?.mac === dev.mac &&
                              busyAction.kind === "unpair";
                            const isConfirming = confirmUnpairMac === dev.mac;
                            return (
                              <div key={dev.mac} className="device-row">
                                <div className="device-row-info">
                                  <span
                                    className={`live-dot ${dev.connected ? "" : "stale"}`}
                                  />
                                  <div className="device-row-text">
                                    <span className="device-row-name">{dev.name}</span>
                                    <span className="device-row-sub">
                                      {dev.connected
                                        ? dev.batteryLevel !== null
                                          ? t.connectedWithBattery(dev.batteryLevel)
                                          : t.connected
                                        : t.pairedNotConnected}
                                    </span>
                                  </div>
                                </div>

                                <div className="device-row-actions">
                                  <Button
                                    variant={dev.connected ? "glass" : "filled"}
                                    size="sm"
                                    loading={isConnecting}
                                    disabled={busyAction !== null && !isConnecting}
                                    onClick={() => void handleToggleConnection(dev)}
                                  >
                                    {dev.connected ? t.disconnect : t.connect}
                                  </Button>

                                  {isConfirming ? (
                                    <Button
                                      variant="glass"
                                      size="sm"
                                      destructive
                                      disabled={busyAction !== null}
                                      onClick={() => void handleUnpair(dev)}
                                    >
                                      {t.confirmRemove}
                                    </Button>
                                  ) : (
                                    <Button
                                      variant="glass"
                                      size="sm"
                                      icon={<Trash2 size={12} />}
                                      aria-label={t.removeAria(dev.name)}
                                      loading={isUnpairing}
                                      disabled={busyAction !== null && !isUnpairing}
                                      onClick={() => void handleUnpair(dev)}
                                    />
                                  )}
                                </div>
                              </div>
                            );
                          })}
                        </div>
                      ) : (
                        <div className="pairing-hint">{t.noPairedDevicesHint}</div>
                      )}
                    </div>

                    {pairingOpen && (
                      <div className="pairing-box">
                        <div className="device-section-header">
                          <span className="section-heading">{t.scanPairingTitle}</span>
                          <Button
                            variant="glass"
                            size="sm"
                            icon={<RefreshCw size={12} />}
                            aria-label={t.rescan}
                            loading={scanning}
                            onClick={() => void handleStartScan()}
                          />
                        </div>

                        <div className="pairing-hint">{t.pairingInstructions}</div>

                        {scanning ? (
                          <div className="pairing-loading">
                            <Spinner size="sm" />
                            <span>{t.searchingPairable}</span>
                          </div>
                        ) : discovered.length > 0 ? (
                          <div className="device-list">
                            {discovered.map((item) => (
                              <div key={item.id} className="device-row">
                                <div className="device-row-info">
                                  <span className="device-row-name">{item.name}</span>
                                  {item.isAppleAudio && (
                                    <span className="apple-tag">Apple</span>
                                  )}
                                </div>
                                <Button
                                  variant="filled"
                                  size="sm"
                                  loading={pairingId === item.id}
                                  disabled={pairingId !== null}
                                  onClick={() => void handlePair(item)}
                                >
                                  {t.pair}
                                </Button>
                              </div>
                            ))}
                          </div>
                        ) : (
                          <div className="pairing-hint">{t.noPairableFound}</div>
                        )}

                        <div className="pairing-footer">
                          <span className="setting-hint">{t.pairingSystemHelp}</span>
                          <Button
                            variant="glass"
                            size="sm"
                            icon={<ExternalLink size={12} />}
                            onClick={() => void openBluetoothSettings()}
                          >
                            {t.systemBluetoothSettings}
                          </Button>
                        </div>
                      </div>
                    )}
                  </div>
                )}

                {/* Route 3: Settings */}
                {route === "settings" && (
                  <div key="settings" className="page-stage">
                    <div className="settings-card">
                      <div className="section-heading">{t.settingsSectionHeading}</div>

                      <div className="setting-row stacked">
                        <span className="setting-label">{t.popupPositionLabel}</span>
                        <SegmentedControl
                          className="segmented-cols-2"
                          size="sm"
                          items={positionOptions}
                          value={settings.popupPosition}
                          onValueChange={(val) =>
                            void patchSettings({ popupPosition: val as PopupPosition })
                          }
                        />
                      </div>

                      <div className="setting-row stacked">
                        <span className="setting-label">{t.proximityRangeLabel}</span>
                        <SegmentedControl
                          className="segmented-cols-3"
                          size="sm"
                          items={rssiPresets}
                          value={rssiToPreset(settings.rssiThreshold)}
                          onValueChange={(val) =>
                            void patchSettings({ rssiThreshold: Number(val) })
                          }
                        />
                      </div>

                      <div className="setting-row stacked">
                        <div className="setting-row">
                          <span className="setting-label">{t.autoDismissLabel}</span>
                          <span className="setting-value-tag">
                            {t.secondsShort(settings.popupDurationSecs)}
                          </span>
                        </div>
                        <Slider
                          aria-label={t.autoDismissLabel}
                          min={3}
                          max={10}
                          step={1}
                          value={settings.popupDurationSecs}
                          onValueChange={(val) =>
                            void patchSettings({ popupDurationSecs: Math.round(val) })
                          }
                        />
                      </div>

                      {snapshot && snapshot.modelId !== 0 && pairedAppleCount > 1 && (
                        <div className="setting-row">
                          <div className="setting-label-group">
                            <span className="setting-label">{t.lockModelLabel}</span>
                            <span className="setting-hint">
                              {t.lockModelHint(snapshot.modelName)}
                            </span>
                          </div>
                          <Switch
                            aria-label={t.lockModelLabel}
                            checked={isLockedToCurrent}
                            onCheckedChange={(checked) =>
                              void patchSettings({
                                lockedModelId: checked ? snapshot.modelId : null,
                              })
                            }
                          />
                        </div>
                      )}

                      <div className="setting-row">
                        <div className="setting-label-group">
                          <span className="setting-label">
                            {t.launchAtStartupLabel}
                          </span>
                          <span className="setting-hint">{t.launchAtStartupHint}</span>
                        </div>
                        <Switch
                          aria-label={t.launchAtStartupLabel}
                          checked={settings.launchAtStartup}
                          onCheckedChange={(checked) =>
                            void patchSettings({ launchAtStartup: checked })
                          }
                        />
                      </div>

                      <div className="setting-row stacked">
                        <span className="setting-label">{t.languageLabel}</span>
                        <SegmentedControl
                          className="segmented-cols-2"
                          size="sm"
                          items={LANGUAGE_OPTIONS}
                          value={lang}
                          onValueChange={(val) =>
                            void patchSettings({ language: val as AppLanguage })
                          }
                        />
                      </div>
                    </div>

                    <div className="about-card">
                      <div className="about-meta">
                        <span className="about-version">
                          PodsPal · {t.versionLabel(appVersion)}
                        </span>
                        <span className="about-repo">{GITHUB_REPO_DISPLAY}</span>
                      </div>
                      <Button
                        variant="glass"
                        size="sm"
                        icon={<ExternalLink size={12} />}
                        aria-label={t.openGithubAria}
                        title={GITHUB_REPO_URL}
                        onClick={() => void openExternalUrl(GITHUB_REPO_URL)}
                      >
                        GitHub
                      </Button>
                    </div>
                  </div>
                )}
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
