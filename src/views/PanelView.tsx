import { useEffect, useState } from "react";
import { Button, Glass, SegmentedControl, Slider, Spinner, Switch } from "glisse";
import {
  Bluetooth,
  BluetoothOff,
  ExternalLink,
  Headphones,
  Plus,
  RefreshCw,
  Trash2,
  X,
} from "lucide-react";

import { BatteryCapsule } from "../components/BatteryCapsule";
import { HeadphoneArtwork } from "../components/HeadphoneArtwork";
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

type PanelTab = "devices" | "settings";

const NAV_TABS = [
  { value: "devices", label: "设备" },
  { value: "settings", label: "设置" },
];

const RSSI_PRESETS = [
  { value: "-55", label: "近距离" },
  { value: "-65", label: "标准" },
  { value: "-75", label: "远距离" },
];

const POSITION_OPTIONS = [
  { value: "bottom-center", label: "底部居中" },
  { value: "bottom-right", label: "右下角" },
];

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
  const [activeTab, setActiveTab] = useState<PanelTab>("devices");
  const [snapshot, setSnapshot] = useState<PodsSnapshot | null>(null);
  const [pairedDevices, setPairedDevices] = useState<PairedAppleDevice[]>([]);
  const [adapterStatus, setAdapterStatus] = useState<AdapterStatus>({
    status: "active",
  });
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [nowMs, setNowMs] = useState(() => Date.now());

  // Device management interaction states
  const [busyMac, setBusyMac] = useState<string | null>(null);
  const [confirmUnpairMac, setConfirmUnpairMac] = useState<string | null>(null);
  const [pairingOpen, setPairingOpen] = useState(false);
  const [scanning, setScanning] = useState(false);
  const [discovered, setDiscovered] = useState<DiscoveredDevice[]>([]);
  const [pairingId, setPairingId] = useState<string | null>(null);
  const [feedback, setFeedback] = useState<{
    text: string;
    isError?: boolean;
  } | null>(null);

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

  async function handleToggleConnection(device: PairedAppleDevice) {
    setBusyMac(device.mac);
    setConfirmUnpairMac(null);
    setFeedback(null);
    try {
      const updated = device.connected
        ? await disconnectBluetoothDevice(device.mac)
        : await connectBluetoothDevice(device.mac);
      setPairedDevices(updated);
      setFeedback({
        text: device.connected
          ? `已断开「${device.name}」`
          : `已向「${device.name}」发起连接`,
      });
    } catch (err) {
      setFeedback({ text: toErrorMessage(err), isError: true });
    } finally {
      setBusyMac(null);
    }
  }

  async function handleUnpair(device: PairedAppleDevice) {
    if (confirmUnpairMac !== device.mac) {
      setConfirmUnpairMac(device.mac);
      return;
    }
    setBusyMac(device.mac);
    setConfirmUnpairMac(null);
    setFeedback(null);
    try {
      const updated = await unpairBluetoothDevice(device.mac);
      setPairedDevices(updated);
      setFeedback({ text: `已移除「${device.name}」配对记录` });
    } catch (err) {
      setFeedback({ text: toErrorMessage(err), isError: true });
    } finally {
      setBusyMac(null);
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

  const isLockedToCurrent =
    snapshot !== null && settings.lockedModelId === snapshot.modelId;

  const statusText =
    adapterStatus.status === "active"
      ? "蓝牙监听中"
      : adapterStatus.status === "bluetooth-off"
        ? "蓝牙已关闭"
        : adapterStatus.status === "unavailable"
          ? "未检测到蓝牙"
          : "监听异常";

  return (
    <div className="window-viewport">
      <div className="window-shell">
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
            {/* Header */}
            <div className="panel-header">
              <div className="brand-row">
                <div className="brand-mark">
                  <Headphones size={14} strokeWidth={2.4} />
                </div>
                <span className="brand-title">PodsPal</span>
                <span className="status-pill">
                  {adapterStatus.status === "active" ? (
                    <Bluetooth size={11} color="#0A84FF" />
                  ) : (
                    <BluetoothOff size={11} color="#FF453A" />
                  )}
                  {statusText}
                </span>
              </div>

              <Button
                variant="glass"
                size="sm"
                icon={<X size={13} />}
                aria-label="收起面板"
                onClick={() => void hidePanelWindow()}
              />
            </div>

            {/* Navigation */}
            <div className="panel-nav">
              <SegmentedControl
                className="segmented-nav"
                size="sm"
                items={NAV_TABS}
                value={activeTab}
                onValueChange={(val) => setActiveTab(val as PanelTab)}
              />
            </div>

            <div className="panel-scroll">
              {adapterStatus.status !== "active" && (
                <div className="alert-banner">
                  <span>
                    {adapterStatus.status === "bluetooth-off"
                      ? "请开启 Windows 蓝牙以管理耳机与监听开盖"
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

              {activeTab === "devices" ? (
                <>
                  {/* Live Battery Status Card */}
                  <Glass variant="clear" className="device-card">
                    {snapshot ? (
                      <>
                        <div className="device-card-top">
                          <div className="popup-title-group">
                            <span
                              className={`live-dot ${snapshot.isLive ? "" : "stale"}`}
                            />
                            <span className="popup-title">{snapshot.modelName}</span>
                          </div>
                        </div>

                        <div className="artwork-stage" style={{ height: 54 }}>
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
                            />
                          </div>
                        )}

                        <div className="device-meta-line">
                          <span>{formatRssiLabel(snapshot.rssi)}</span>
                          <span>{formatRelativeTime(snapshot.lastSeenMs, nowMs)}</span>
                        </div>
                      </>
                    ) : (
                      <div className="compact-empty">
                        <div className="compact-empty-icon">
                          <Headphones size={17} />
                        </div>
                        <div className="device-row-text">
                          <span className="device-row-name">
                            {pairedDevices.length > 0
                              ? "未检测到活跃电量广播"
                              : "暂未配对 Apple 耳机"}
                          </span>
                          <span className="device-row-sub">
                            {pairedDevices.length > 0
                              ? "打开充电盒盖或连接耳机后将自动显示电量"
                              : "点击下方按钮配对你的 AirPods 或 Beats"}
                          </span>
                        </div>
                      </div>
                    )}
                  </Glass>

                  {/* Paired Devices Manager */}
                  <Glass variant="clear" className="settings-card">
                    <div className="device-section-header">
                      <span className="section-heading">我的耳机</span>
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
                        {pairingOpen ? "收起" : "配对新耳机"}
                      </Button>
                    </div>

                    {pairedDevices.length > 0 ? (
                      <div className="device-list">
                        {pairedDevices.map((dev) => {
                          const isBusy = busyMac === dev.mac;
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
                                    {dev.connected ? "已连接" : "已配对 · 未连接"}
                                  </span>
                                </div>
                              </div>

                              <div className="device-row-actions">
                                <Button
                                  variant={dev.connected ? "glass" : "filled"}
                                  size="sm"
                                  loading={isBusy}
                                  disabled={busyMac !== null}
                                  onClick={() => void handleToggleConnection(dev)}
                                >
                                  {dev.connected ? "断开" : "连接"}
                                </Button>

                                {isConfirming ? (
                                  <Button
                                    variant="glass"
                                    size="sm"
                                    destructive
                                    disabled={busyMac !== null}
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
                                    disabled={busyMac !== null}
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
                        当前电脑还没有已配对的 AirPods / Beats 设备。
                      </div>
                    )}
                  </Glass>

                  {/* Inline Pairing Scanner */}
                  {pairingOpen && (
                    <Glass variant="clear" className="pairing-box">
                      <div className="device-section-header">
                        <span className="section-heading">配对新耳机</span>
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
                        打开充电盒盖并长按背面设置按钮，直到状态指示灯呈白色闪烁。
                      </div>

                      {scanning ? (
                        <div className="pairing-loading">
                          <Spinner size="sm" />
                          <span>正在搜索附近处于配对模式的设备…</span>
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
                          暂未发现可配对设备，请确认耳机白灯闪烁后点击右上角重新扫描。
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
                </>
              ) : (
                /* Settings Tab */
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

                  {snapshot && pairedDevices.length > 1 && (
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
              )}
            </div>
          </div>
        </Glass>
      </div>
    </div>
  );
}
