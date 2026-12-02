import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import {
  DEFAULT_SETTINGS,
  type AdapterStatus,
  type AppSettings,
  type PodsSnapshot,
} from "../types/pods";

export const EVENTS = {
  STATE_UPDATED: "pods://state-updated",
  POPUP_TRIGGER: "pods://popup-trigger",
  ADAPTER_STATUS: "pods://adapter-status",
  VIBRANCY_CHANGED: "pods://vibrancy-changed",
} as const;

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export async function getSnapshot(): Promise<PodsSnapshot | null> {
  if (!isTauriRuntime()) return null;
  return invoke<PodsSnapshot | null>("get_snapshot");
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

export async function getVibrancyState(): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  return invoke<boolean>("get_vibrancy_state");
}

export async function triggerDemoPopup(modelKey: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("trigger_demo_popup", { modelKey });
}

export async function dismissPopup(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("dismiss_popup");
}

export async function hidePanelWindow(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("hide_panel_window");
}

export async function restartBleWatcher(): Promise<AdapterStatus> {
  if (!isTauriRuntime()) return { status: "active" };
  return invoke<AdapterStatus>("restart_ble_watcher");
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
