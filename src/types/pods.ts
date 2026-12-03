export type HeadphoneCategory =
  | "air-pods"
  | "air-pods-pro"
  | "air-pods-max"
  | "beats-buds"
  | "beats-over-ear"
  | "generic-buds"
  | "generic-over-ear";

export interface BatteryReading {
  level: number | null;
  charging: boolean;
}

export interface PodsSnapshot {
  mac?: string | null;
  modelId: number;
  modelName: string;
  category: HeadphoneCategory;
  isSingleUnit: boolean;
  left: BatteryReading;
  right: BatteryReading;
  case: BatteryReading;
  caseCached?: boolean;
  lidOpen: boolean;
  lidCounter: number;
  accentHex: string;
  rssi: number;
  lastSeenMs: number;
  isLive: boolean;
}

export type PopupPosition = "bottom-center" | "bottom-right";

export type AppLanguage = "zh-CN" | "en";

export interface AppSettings {
  popupPosition: PopupPosition;
  popupDurationSecs: number;
  rssiThreshold: number;
  cooldownSecs: number;
  lockedModelId: number | null;
  launchAtStartup: boolean;
  language: AppLanguage;
}

export interface PairedAppleDevice {
  mac: string;
  modelId: number;
  name: string;
  connected: boolean;
  isApple: boolean;
  category: HeadphoneCategory;
  batteryLevel: number | null;
}

export interface DiscoveredDevice {
  id: string;
  name: string;
  isAppleAudio: boolean;
}

export type AdapterStatus =
  | { status: "active" }
  | { status: "bluetooth-off" }
  | { status: "unavailable" }
  | { status: "error"; message: string };

export interface AudioVolumeState {
  level: number;
  muted: boolean;
  available: boolean;
}

export const DEFAULT_VOLUME: AudioVolumeState = {
  level: 50,
  muted: false,
  available: true,
};

export const DEFAULT_SETTINGS: AppSettings = {
  popupPosition: "bottom-center",
  popupDurationSecs: 5,
  rssiThreshold: -65,
  cooldownSecs: 15,
  lockedModelId: null,
  launchAtStartup: false,
  language: "zh-CN",
};
