import { useEffect, useState } from "react";
import { Button, Glass, SegmentedControl, Slider, Switch } from "glisse";
import {
  Bluetooth,
  BluetoothOff,
  Headphones,
  RefreshCw,
  X,
} from "lucide-react";

import { BatteryCapsule } from "../components/BatteryCapsule";
import { HeadphoneArtwork } from "../components/HeadphoneArtwork";
import { formatRelativeTime, formatRssiLabel } from "../lib/battery";
import {
  EVENTS,
  getAdapterStatus,
  getPairedDevices,
  getSettings,
  getSnapshot,
  hidePanelWindow,
  restartBleWatcher,
  subscribeEvent,
  updateSettings,
} from "../lib/tauri";
import {
  DEFAULT_SETTINGS,
  type AdapterStatus,
  type AppSettings,
  type PairedAppleDevice,
  type PodsSnapshot,
  type PopupPosition,
} from "../types/pods";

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
  const [pairedDevices, setPairedDevices] = useState<PairedAppleDevice[]>([]);
  const [adapterStatus, setAdapterStatus] = useState<AdapterStatus>({
    status: "active",
  });
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [nowMs, setNowMs] = useState(() => Date.now());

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

  const pairedNames = pairedDevices.map((d) => d.name).join("、");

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

            <div className="panel-scroll">
              {adapterStatus.status !== "active" && (
                <div className="alert-banner">
                  <span>
                    {adapterStatus.status === "bluetooth-off"
                      ? "请开启 Windows 蓝牙以监听开盖信号"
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

              {/* Live Device Status Card */}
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
                      <span>{formatRelativeTime(snapshot.lastSeenMs, nowMs)}</span>
                    </div>
                  </>
                ) : (
                  <div className="empty-state">
                    <div className="empty-icon">
                      <Headphones size={20} />
                    </div>
                    <div className="empty-title">
                      {pairedDevices.length > 0
                        ? "未检测到已配对耳机"
                        : "暂未发现已配对的 Apple 耳机"}
                    </div>
                    <div className="empty-subtitle">
                      {pairedDevices.length > 0
                        ? `已绑定「${pairedNames}」，打开充电盒盖或靠近电脑时将自动显示电量。`
                        : "请先在 Windows 蓝牙设置中配对你的 AirPods 或 Beats。"}
                    </div>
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
            </div>
          </div>
        </Glass>
      </div>
    </div>
  );
}
