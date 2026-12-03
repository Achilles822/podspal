import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { Button, Glass, SegmentedControl, Slider, Spinner, Switch } from "glisse";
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
  X,
} from "lucide-react";

import { BatteryCapsule } from "../components/BatteryCapsule";
import { HeadphoneArtwork } from "../components/HeadphoneArtwork";
import { PodsPalLogo } from "../components/PodsPalLogo";
import { formatRelativeTime, formatRssiLabel } from "../lib/battery";
import {
  connectBluetoothDevice,
  disconnectBluetoothDevice,
  EVENTS,
  getAdapterStatus,
  getPairedDevices,
  getSettings,
  getSnapshot,
  hidePanelWindow,
  openBluetoothSettings,
  pairBluetoothDevice,
  refreshBatteryNow,
  restartBleWatcher,
  scanPairableDevices,
  subscribeEvent,
  unpairBluetoothDevice,
  updateSettings,
} from "../lib/tauri";
import {
  DEFAULT_SETTINGS,
  type AdapterStatus,
  type AppSettings,
  type DiscoveredDevice,
  type PairedAppleDevice,
  type PodsSnapshot,
  type PopupPosition,
} from "../types/pods";

type PanelRoute = "home" | "devices" | "settings";

const RSSI_PRESETS = [
  { value: "-55", label: "近距离" },
  { value: "-65", label: "标准" },
  { value: "-75", label: "远距离" },
];

const POSITION_OPTIONS = [
  { value: "bottom-center", label: "底部居中" },
  { value: "bottom-right", label: "右下角" },
];

// Overhead inside .panel-shell: 2px borders + 28px vertical padding + 28px header + 10px gap
const SHELL_CHROME_HEIGHT = 68;
const MAX_SHELL_HEIGHT = 516;

function rssiToPreset(rssi: number): string {
  if (rssi >= -60) return "-55";
  if (rssi >= -70) return "-65";
  return "-75";
}

function toErrorMessage(err: unknown): string {
  if (typeof err === "string") return err;
  if (err instanceof Error) return err.message;
  return "操作未能完成，请重试";
}

export function PanelView() {
  const [route, setRoute] = useState<PanelRoute>("home");
  const [snapshot, setSnapshot] = useState<PodsSnapshot | null>(null);
  const [pairedDevices, setPairedDevices] = useState<PairedAppleDevice[]>([]);
  const [adapterStatus, setAdapterStatus] = useState<AdapterStatus>({
    status: "active",
  });
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [nowMs, setNowMs] = useState(() => Date.now());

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

  // Smooth Liquid Glass height morphing via ResizeObserver
  const measureRef = useRef<HTMLDivElement | null>(null);
  const [shellHeight, setShellHeight] = useState<number | null>(null);

  const syncShellHeight = useCallback(() => {
    const el = measureRef.current;
    if (!el) return;
    const measured = Math.ceil(el.scrollHeight);
    if (measured > 0) {
      setShellHeight(Math.min(MAX_SHELL_HEIGHT, measured + SHELL_CHROME_HEIGHT));
    }
  }, []);

  useLayoutEffect(() => {
    syncShellHeight();
    const el = measureRef.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(() => syncShellHeight());
    observer.observe(el);
    return () => observer.disconnect();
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
  ]);

  useEffect(() => {
    let mounted = true;

    async function bootstrap() {
      const [snap, paired, status, loadedSettings] = await Promise.all([
        getSnapshot(),
        getPairedDevices(),
        getAdapterStatus(),
        getSettings(),
      ]);
      if (!mounted) return;
      setSnapshot(snap);
      setPairedDevices(paired);
      setAdapterStatus(status);
      setSettings(loadedSettings);
    }

    bootstrap();

    const unlisteners: Array<() => void> = [];

    subscribeEvent<PodsSnapshot | null>(EVENTS.STATE_UPDATED, (next) => {
      setSnapshot(next);
      setNowMs(Date.now());
    }).then((fn) => unlisteners.push(fn));

    subscribeEvent<PairedAppleDevice[]>(EVENTS.PAIRED_UPDATED, (list) => {
      setPairedDevices(list);
    }).then((fn) => unlisteners.push(fn));

    subscribeEvent<AdapterStatus>(EVENTS.ADAPTER_STATUS, (next) => {
      setAdapterStatus(next);
    }).then((fn) => unlisteners.push(fn));

    const clock = window.setInterval(() => setNowMs(Date.now()), 5000);

    return () => {
      mounted = false;
      window.clearInterval(clock);
      unlisteners.forEach((fn) => fn());
    };
  }, []);

  useEffect(() => {
    if (!feedback) return;
    const timer = window.setTimeout(() => setFeedback(null), 4000);
    return () => window.clearTimeout(timer);
  }, [feedback]);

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
      setPairedDevices(updated);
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
          ? `已断开「${device.name}」`
          : after?.connected
            ? `已连接「${device.name}」`
            : `已向「${device.name}」发起连接`,
      });
    } catch (err) {
      setFeedback({ text: toErrorMessage(err), isError: true });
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
          text: `未能从系统完全移除「${device.name}」，可前往系统蓝牙设置手动删除`,
          isError: true,
        });
      } else {
        setFeedback({ text: `已移除「${device.name}」配对记录` });
      }
    } catch (err) {
      setFeedback({ text: toErrorMessage(err), isError: true });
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
      setFeedback({ text: toErrorMessage(err), isError: true });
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
      setFeedback({ text: `已成功配对「${item.name}」` });
    } catch (err) {
      setFeedback({ text: toErrorMessage(err), isError: true });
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
      ? "蓝牙监听中"
      : adapterStatus.status === "bluetooth-off"
        ? "蓝牙已关闭"
        : adapterStatus.status === "unavailable"
          ? "未检测到蓝牙"
          : "监听异常";

  const pageTitle =
    route === "devices" ? "设备管理" : route === "settings" ? "设置" : "PodsPal";

  return (
    <div
      className="panel-viewport"
      onMouseDown={(e) => {
        // Clicking the transparent area above the morphed card dismisses the panel cleanly
        // without accidentally triggering when card height morphs between mousedown & mouseup.
        if (e.target === e.currentTarget) {
          void hidePanelWindow();
        }
      }}
    >
      <div
        className="window-shell panel-shell"
        style={shellHeight ? { height: `${shellHeight}px` } : undefined}
      >
        <div
          className="ambient-orb"
          style={{
            background: `radial-gradient(circle at 18% 12%, ${
              snapshot?.accentHex ?? "#5AC8FA"
            }77 0%, transparent 52%), radial-gradient(circle at 86% 88%, #0A84FF44 0%, transparent 50%)`,
          }}
        />

        <Glass variant="clear" className="glass-surface">
          <div className="panel-inner">
            {/* Compact Header with top-right Device + Settings + Close icons */}
            <div className="panel-header">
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
                      aria-label="返回"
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
                  aria-label="设备管理"
                  onClick={() => {
                    setRoute((prev) => (prev === "devices" ? "home" : "devices"));
                    setConfirmUnpairMac(null);
                  }}
                />
                <Button
                  variant={route === "settings" ? "filled" : "glass"}
                  size="sm"
                  icon={<Settings size={13} />}
                  aria-label="设置"
                  onClick={() => {
                    setRoute((prev) => (prev === "settings" ? "home" : "settings"));
                    setConfirmUnpairMac(null);
                  }}
                />
                <Button
                  variant="glass"
                  size="sm"
                  icon={<X size={13} />}
                  aria-label="收起面板"
                  onClick={() => void hidePanelWindow()}
                />
              </div>
            </div>

            <div className="panel-scroll">
              <div ref={measureRef} className="panel-measure">
                {adapterStatus.status !== "active" && (
                  <div className="alert-banner">
                    <span>
                      {adapterStatus.status === "bluetooth-off"
                        ? "请开启 Windows 蓝牙以监听与管理耳机"
                        : adapterStatus.status === "error"
                          ? adapterStatus.message
                          : "未发现可用蓝牙适配器"}
                    </span>
                    <Button
                      variant="glass"
                      size="sm"
                      icon={<RefreshCw size={12} />}
                      aria-label="重试蓝牙监听"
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
                      aria-label="关闭提示"
                      onClick={() => setFeedback(null)}
                    />
                  </div>
                )}

                {/* Route 1: Home */}
                {route === "home" && (
                  <div key="home" className="page-stage">
                    <Glass variant="clear" className="device-card">
                      {pairedDevices.length === 0 ? (
                        <div className="empty-state">
                          <div className="empty-icon">
                            <Headphones size={21} />
                          </div>
                          <div className="empty-title">暂未配对耳机</div>
                          <div className="empty-subtitle">
                            配对 AirPods、Beats 或其他蓝牙耳机后，连接或开盖即可自动显示液态玻璃电量卡片。
                          </div>
                          <div className="empty-actions">
                            <Button
                              variant="filled"
                              size="sm"
                              icon={<Plus size={13} />}
                              onClick={handleGoToPair}
                            >
                              去配对
                            </Button>
                          </div>
                        </div>
                      ) : snapshot ? (
                        <>
                          <div className="device-card-top">
                            <div className="popup-title-group">
                              <span className="live-dot" />
                              <span className="popup-title">{snapshot.modelName}</span>
                            </div>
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
                                {activePaired.connected ? "断开" : "连接"}
                              </Button>
                            )}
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
                                label="耳机电量"
                                badge="🎧"
                                reading={snapshot.left}
                              />
                            </div>
                          ) : (
                            <div className="capsules-grid">
                              <BatteryCapsule
                                label="左耳"
                                badge="L"
                                reading={snapshot.left}
                              />
                              <BatteryCapsule
                                label="右耳"
                                badge="R"
                                reading={snapshot.right}
                              />
                              <BatteryCapsule
                                label="充电盒"
                                badge="盒"
                                reading={snapshot.case}
                                cached={Boolean(snapshot.caseCached)}
                              />
                            </div>
                          )}

                          <div className="device-meta-line">
                            <span>
                              {snapshot.rssi === 0
                                ? "蓝牙已连接"
                                : formatRssiLabel(snapshot.rssi)}
                            </span>
                            <span>{formatRelativeTime(snapshot.lastSeenMs, nowMs)}</span>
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
                                aria-label="刷新电量"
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
                                断开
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
                                label="耳机电量"
                                badge="🎧"
                                reading={{
                                  level: connectedPaired.batteryLevel,
                                  charging: false,
                                }}
                              />
                            </div>
                          ) : (
                            <div className="connected-sync-hint">
                              蓝牙已连接 · 正在等待耳机电量广播（开盖可立即刷新）
                            </div>
                          )}

                          <div className="device-meta-line">
                            <span>蓝牙已连接</span>
                            <span>{connectedPaired.isApple ? "BLE 电量同步中" : "已就绪"}</span>
                          </div>
                        </>
                      ) : (
                        <div className="empty-state">
                          <div className="empty-icon">
                            <Headphones size={20} />
                          </div>
                          <div className="empty-title">耳机未在附近</div>
                          <div className="empty-subtitle">
                            {primaryPaired
                              ? primaryPaired.isApple
                                ? `已绑定「${primaryPaired.name}」，靠近电脑并打开充电盒盖即可显示电量。`
                                : `已绑定「${primaryPaired.name}」，连接耳机后即可自动显示状态与电量。`
                              : "靠近电脑开盖或连接蓝牙耳机即可显示电量。"}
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
                                尝试连接
                              </Button>
                              <Button
                                variant="glass"
                                size="sm"
                                onClick={() => setRoute("devices")}
                              >
                                管理设备
                              </Button>
                            </div>
                          )}
                        </div>
                      )}
                    </Glass>
                  </div>
                )}

                {/* Route 2: Device Management */}
                {route === "devices" && (
                  <div key="devices" className="page-stage">
                    <Glass variant="clear" className="settings-card">
                      <div className="device-section-header">
                        <span className="section-heading">已配对耳机</span>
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
                          {pairingOpen ? "收起扫描" : "配对新耳机"}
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
                                          ? `已连接 · ${dev.batteryLevel}%`
                                          : "已连接"
                                        : "已配对 · 未连接"}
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
                                    {dev.connected ? "断开" : "连接"}
                                  </Button>

                                  {isConfirming ? (
                                    <Button
                                      variant="glass"
                                      size="sm"
                                      destructive
                                      disabled={busyAction !== null}
                                      onClick={() => void handleUnpair(dev)}
                                    >
                                      确认移除
                                    </Button>
                                  ) : (
                                    <Button
                                      variant="glass"
                                      size="sm"
                                      icon={<Trash2 size={12} />}
                                      aria-label={`移除 ${dev.name}`}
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
                        <div className="pairing-hint">
                          当前电脑还没有已配对的蓝牙耳机，支持 AirPods、Beats 及其他常见品牌。
                        </div>
                      )}
                    </Glass>

                    {pairingOpen && (
                      <Glass variant="clear" className="pairing-box">
                        <div className="device-section-header">
                          <span className="section-heading">扫描配对模式设备</span>
                          <Button
                            variant="glass"
                            size="sm"
                            icon={<RefreshCw size={12} />}
                            aria-label="重新扫描"
                            loading={scanning}
                            onClick={() => void handleStartScan()}
                          />
                        </div>

                        <div className="pairing-hint">
                          将耳机置于配对模式（如 AirPods 开盖长按背面按钮至白灯闪烁，或其他耳机长按电源键）。
                        </div>

                        {scanning ? (
                          <div className="pairing-loading">
                            <Spinner size="sm" />
                            <span>正在搜索附近可配对设备…</span>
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
                                  配对
                                </Button>
                              </div>
                            ))}
                          </div>
                        ) : (
                          <div className="pairing-hint">
                            暂未发现可配对设备，确认白灯闪烁后点击右上角重新扫描。
                          </div>
                        )}

                        <div className="pairing-footer">
                          <span className="setting-hint">配对遇到系统验证？</span>
                          <Button
                            variant="glass"
                            size="sm"
                            icon={<ExternalLink size={12} />}
                            onClick={() => void openBluetoothSettings()}
                          >
                            系统蓝牙设置
                          </Button>
                        </div>
                      </Glass>
                    )}
                  </div>
                )}

                {/* Route 3: Settings */}
                {route === "settings" && (
                  <div key="settings" className="page-stage">
                    <Glass variant="clear" className="settings-card">
                      <div className="section-heading">弹窗与感应设置</div>

                      <div className="setting-row stacked">
                        <span className="setting-label">弹窗位置</span>
                        <SegmentedControl
                          className="segmented-cols-2"
                          size="sm"
                          items={POSITION_OPTIONS}
                          value={settings.popupPosition}
                          onValueChange={(val) =>
                            void patchSettings({ popupPosition: val as PopupPosition })
                          }
                        />
                      </div>

                      <div className="setting-row stacked">
                        <span className="setting-label">防误弹感应距离</span>
                        <SegmentedControl
                          className="segmented-cols-3"
                          size="sm"
                          items={RSSI_PRESETS}
                          value={rssiToPreset(settings.rssiThreshold)}
                          onValueChange={(val) =>
                            void patchSettings({ rssiThreshold: Number(val) })
                          }
                        />
                      </div>

                      <div className="setting-row stacked">
                        <div className="setting-row">
                          <span className="setting-label">自动消失时长</span>
                          <span className="setting-value-tag">
                            {settings.popupDurationSecs} 秒
                          </span>
                        </div>
                        <Slider
                          aria-label="自动消失时长"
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
                            <span className="setting-label">仅响应当前机型</span>
                            <span className="setting-hint">
                              仅关注 {snapshot.modelName}
                            </span>
                          </div>
                          <Switch
                            aria-label="仅响应当前机型"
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
                          <span className="setting-label">开机自动启动</span>
                          <span className="setting-hint">登录后静默驻留托盘</span>
                        </div>
                        <Switch
                          aria-label="开机自动启动"
                          checked={settings.launchAtStartup}
                          onCheckedChange={(checked) =>
                            void patchSettings({ launchAtStartup: checked })
                          }
                        />
                      </div>
                    </Glass>
                  </div>
                )}
              </div>
            </div>
          </div>
        </Glass>
      </div>
    </div>
  );
}
