import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import pkg from "../../package.json";

import {
  DEFAULT_SETTINGS,
  DEFAULT_VOLUME,
  type AdapterStatus,
  type AppSettings,
  type AudioVolumeState,
  type DiscoveredDevice,
  type PairedAppleDevice,
  type PodsSnapshot,
} from "../types/pods";

export const EVENTS = {
  STATE_UPDATED: "pods://state-updated",
  POPUP_TRIGGER: "pods://popup-trigger",
  ADAPTER_STATUS: "pods://adapter-status",
  PAIRED_UPDATED: "pods://paired-updated",
  SETTINGS_UPDATED: "pods://settings-updated",
  PANEL_TRANSITION: "pods://panel-transition",
} as const;

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export async function getSnapshot(): Promise<PodsSnapshot | null> {
  if (!isTauriRuntime()) return null;
  return invoke<PodsSnapshot | null>("get_snapshot");
}

export async function getPairedDevices(): Promise<PairedAppleDevice[]> {
  if (!isTauriRuntime()) return [];
  return invoke<PairedAppleDevice[]>("get_paired_devices");
}

export async function getAdapterStatus(): Promise<AdapterStatus> {
  if (!isTauriRuntime()) return { status: "active" };
  return invoke<AdapterStatus>("get_adapter_status");
}

export async function getSettings(): Promise<AppSettings> {
  if (!isTauriRuntime()) return DEFAULT_SETTINGS;
  return invoke<AppSettings>("get_settings");
}

export async function updateSettings(settings: AppSettings): Promise<AppSettings> {
  if (!isTauriRuntime()) return settings;
  return invoke<AppSettings>("update_settings", { settings });
}

export async function dismissPopup(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("dismiss_popup");
}

export async function hidePanelWindow(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("hide_panel_window");
}

export async function resizePanelHeight(height: number): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("resize_panel_height", { height: Math.round(height) });
}

export async function syncWindowTheme(dark: boolean): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("sync_window_theme", { dark });
}

export async function restartBleWatcher(): Promise<AdapterStatus> {
  if (!isTauriRuntime()) return { status: "active" };
  return invoke<AdapterStatus>("restart_ble_watcher");
}

export async function connectBluetoothDevice(
  mac: string
): Promise<PairedAppleDevice[]> {
  if (!isTauriRuntime()) return [];
  return invoke<PairedAppleDevice[]>("connect_bluetooth_device", { mac });
}

export async function disconnectBluetoothDevice(
  mac: string
): Promise<PairedAppleDevice[]> {
  if (!isTauriRuntime()) return [];
  return invoke<PairedAppleDevice[]>("disconnect_bluetooth_device", { mac });
}

export async function unpairBluetoothDevice(
  mac: string
): Promise<PairedAppleDevice[]> {
  if (!isTauriRuntime()) return [];
  return invoke<PairedAppleDevice[]>("unpair_bluetooth_device", { mac });
}

export async function scanPairableDevices(): Promise<DiscoveredDevice[]> {
  if (!isTauriRuntime()) return [];
  return invoke<DiscoveredDevice[]>("scan_pairable_devices");
}

export async function pairBluetoothDevice(
  deviceId: string
): Promise<PairedAppleDevice[]> {
  if (!isTauriRuntime()) return [];
  return invoke<PairedAppleDevice[]>("pair_bluetooth_device", { deviceId });
}

export async function refreshBatteryNow(): Promise<PairedAppleDevice[]> {
  if (!isTauriRuntime()) return [];
  return invoke<PairedAppleDevice[]>("refresh_battery_now");
}

export async function openBluetoothSettings(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("open_bluetooth_settings");
}

export async function getAppVersion(): Promise<string> {
  if (!isTauriRuntime()) return pkg.version;
  return invoke<string>("get_app_version");
}

export async function openExternalUrl(url: string): Promise<void> {
  if (!isTauriRuntime()) {
    window.open(url, "_blank", "noopener,noreferrer");
    return;
  }
  await invoke("open_external_url", { url });
}

export async function getSystemVolume(): Promise<AudioVolumeState> {
  if (!isTauriRuntime()) return DEFAULT_VOLUME;
  return invoke<AudioVolumeState>("get_system_volume");
}

export async function setSystemVolume(level: number): Promise<AudioVolumeState> {
  const clamped = Math.max(0, Math.min(100, Math.round(level)));
  if (!isTauriRuntime()) {
    return { level: clamped, muted: false, available: true };
  }
  return invoke<AudioVolumeState>("set_system_volume", { level: clamped });
}

export async function setSystemMute(muted: boolean): Promise<AudioVolumeState> {
  if (!isTauriRuntime()) {
    return { ...DEFAULT_VOLUME, muted };
  }
  return invoke<AudioVolumeState>("set_system_mute", { muted });
}

export async function subscribeEvent<T>(
  event: string,
  handler: (payload: T) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen<T>(event, (ev) => handler(ev.payload));
}
