import { useEffect, useState } from "react";
import { Button, Glass, SegmentedControl, Slider, Switch } from "glisse";
import {
  Bluetooth,
  BluetoothOff,
  Headphones,
  RefreshCw,
  Sparkles,
  X,
} from "lucide-react";

import { BatteryCapsule } from "../components/BatteryCapsule";
import { HeadphoneArtwork } from "../components/HeadphoneArtwork";
import { formatRelativeTime, formatRssiLabel } from "../lib/battery";
import {
  EVENTS,
  getAdapterStatus,
  getSettings,
  getSnapshot,
  getVibrancyState,
  hidePanelWindow,
  restartBleWatcher,
  subscribeEvent,
  triggerDemoPopup,
  updateSettings,
} from "../lib/tauri";
import {
  DEFAULT_SETTINGS,
  type AdapterStatus,
  type AppSettings,
  type PodsSnapshot,
  type PopupPosition,
} from "../types/pods";

const DEMO_MODELS = [
  { key: "airpods-pro-2", label: "AirPods Pro 2" },
  { key: "airpods-4", label: "AirPods 4" },
  { key: "airpods-max", label: "AirPods Max" },
  { key: "beats-fit-pro", label: "Beats Fit Pro" },
] as const;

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

export function PanelView() {
  const [snapshot, setSnapshot] = useState<PodsSnapshot | null>(null);
  const [adapterStatus, setAdapterStatus] = useState<AdapterStatus>({
    status: "active",
  });
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [acrylicActive, setAcrylicActive] = useState(false);
  const [nowMs, setNowMs] = useState(() => Date.now());

  useEffect(() => {
    let mounted = true;

    async function bootstrap() {
      const [snap, status, loadedSettings, vibrancy] = await Promise.all([
        getSnapshot(),
        getAdapterStatus(),
        getSettings(),
        getVibrancyState(),
      ]);
      if (!mounted) return;
      setSnapshot(snap);
      setAdapterStatus(status);
      setSettings(loadedSettings);
      setAcrylicActive(vibrancy);
    }

    bootstrap();

    const unlisteners: Array<() => void> = [];

    subscribeEvent<PodsSnapshot>(EVENTS.STATE_UPDATED, (next) => {
      setSnapshot(next);
      setNowMs(Date.now());
    }).then((fn) => unlisteners.push(fn));

    subscribeEvent<AdapterStatus>(EVENTS.ADAPTER_STATUS, (next) => {
      setAdapterStatus(next);
    }).then((fn) => unlisteners.push(fn));

    subscribeEvent<{ acrylicActive: boolean }>(EVENTS.VIBRANCY_CHANGED, (payload) => {
      setAcrylicActive(payload.acrylicActive);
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
    <div
      className={`window-viewport ${
        acrylicActive ? "mode-acrylic" : "mode-transparent"
      }`}
    >
      <div
        className={`window-shell ${
          acrylicActive ? "shell-acrylic" : "shell-transparent"
        }`}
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

          <div className="panel-scroll">
            {/* Bluetooth alert banner if off/error */}
            {adapterStatus.status !== "active" && (
              <div className="alert-banner">
                <span>
                  {adapterStatus.status === "bluetooth-off"
                    ? "请开启 Windows 蓝牙以监听开盖信号"
                    : adapterStatus.status === "error"
                      ? adapterStatus.message
                      : "未发现可用蓝牙适配器，可使用下方演示预览"}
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

            {/* Live Device Status Card */}
            <Glass variant="clear" className="device-card">
              {snapshot ? (
                <>
                  <div className="device-card-top">
                    <div className="popup-title-group">
                      <span
                        className={`live-dot ${
                          snapshot.isDemo
                            ? "demo"
                            : snapshot.isLive
                              ? ""
                              : "stale"
                        }`}
                      />
                      <span className="popup-title">{snapshot.modelName}</span>
                      {snapshot.isDemo && <span className="popup-badge">演示</span>}
                    </div>
                    <Button
                      variant="glass"
                      size="sm"
                      icon={<Sparkles size={12} />}
                      aria-label="重新弹出卡片"
                      onClick={() =>
                        void triggerDemoPopup(
                          snapshot.category === "air-pods-max"
                            ? "airpods-max"
                            : snapshot.category === "beats-buds"
                              ? "beats-fit-pro"
                              : snapshot.category === "air-pods"
                                ? "airpods-4"
                                : "airpods-pro-2"
                        )
                      }
                    />
                  </div>

                  <div className="artwork-stage" style={{ height: 58 }}>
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
                      <BatteryCapsule label="左耳" badge="L" reading={snapshot.left} />
                      <BatteryCapsule label="右耳" badge="R" reading={snapshot.right} />
                      <BatteryCapsule label="充电盒" badge="盒" reading={snapshot.case} />
                    </div>
                  )}

                  <div className="device-meta-line">
                    <span>{formatRssiLabel(snapshot.rssi)}</span>
                    <span>
                      {snapshot.isLive
                        ? formatRelativeTime(snapshot.lastSeenMs, nowMs)
                        : `信号已离开 · ${formatRelativeTime(snapshot.lastSeenMs, nowMs)}`}
                    </span>
                  </div>
                </>
              ) : (
                <div className="empty-state">
                  <div className="empty-icon">
                    <Headphones size={20} />
                  </div>
                  <div className="empty-title">打开 AirPods / Beats 充电盒即可弹窗</div>
                  <div className="empty-subtitle">
                    PodsPal 正在低功耗监听附近广播，无需安装驱动。也可以先预览液态玻璃弹窗效果：
                  </div>
                  <Button
                    variant="filled"
                    size="sm"
                    icon={<Sparkles size={13} />}
                    onClick={() => void triggerDemoPopup("airpods-pro-2")}
                  >
                    预览开盖弹窗
                  </Button>
                </div>
              )}
            </Glass>

            {/* Settings Card */}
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

              {snapshot && !snapshot.isDemo && (
                <div className="setting-row">
                  <div className="setting-label-group">
                    <span className="setting-label">仅响应当前机型</span>
                    <span className="setting-hint">
                      屏蔽周围其他型号（{snapshot.modelName}）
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
                  <span className="setting-label">桌面 Acrylic 穿透</span>
                  <span className="setting-hint">
                    透出 Windows 实时桌面背景
                  </span>
                </div>
                <Switch
                  aria-label="桌面 Acrylic 穿透"
                  checked={settings.enableAcrylic}
                  onCheckedChange={(checked) =>
                    void patchSettings({ enableAcrylic: checked })
                  }
                />
              </div>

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

            {/* Demo preview chips */}
            <Glass variant="clear" className="settings-card">
              <div className="section-heading">液态玻璃弹窗预览</div>
              <div className="demo-grid">
                {DEMO_MODELS.map((item) => (
                  <Button
                    key={item.key}
                    variant="glass"
                    size="sm"
                    onClick={() => void triggerDemoPopup(item.key)}
                  >
                    {item.label}
                  </Button>
                ))}
              </div>
            </Glass>
          </div>
        </div>
      </Glass>
      </div>
    </div>
  );
}
