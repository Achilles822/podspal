import type { AppLanguage } from "../types/pods";

export interface Messages {
  // Navigation & chrome
  appName: string;
  devicesTitle: string;
  settingsTitle: string;
  back: string;
  closePanel: string;
  dismissPopup: string;
  closeNotice: string;
  retryBluetooth: string;
  refreshBattery: string;

  // Adapter status
  statusActive: string;
  statusBluetoothOff: string;
  statusUnavailable: string;
  statusError: string;
  alertBluetoothOff: string;
  alertUnavailable: string;
  genericError: string;

  // Battery & telemetry
  leftEar: string;
  rightEar: string;
  chargingCase: string;
  caseBadge: string;
  headphoneBattery: string;
  batteryWord: string;
  cachedBatteryWord: string;
  cachedCaseTooltip: string;
  chargingWord: string;
  bluetoothConnected: string;
  bleBatterySyncing: string;
  ready: string;
  connectedSyncHint: string;

  // Actions
  connect: string;
  disconnect: string;
  tryConnect: string;
  manageDevices: string;
  goToPair: string;
  pair: string;
  confirmRemove: string;
  removeAria: (name: string) => string;

  // Volume
  volumeLabel: string;
  muteVolume: string;
  unmuteVolume: string;
  volumeUnavailable: string;

  // Home empty states
  noPairedTitle: string;
  noPairedSubtitle: string;
  notNearbyTitle: string;
  notNearbyBoundApple: (name: string) => string;
  notNearbyBoundGeneric: (name: string) => string;
  notNearbyFallback: string;

  // Device management
  pairedHeadphones: string;
  pairNewHeadphones: string;
  hideScan: string;
  connected: string;
  connectedWithBattery: (level: number) => string;
  pairedNotConnected: string;
  noPairedDevicesHint: string;
  scanPairingTitle: string;
  rescan: string;
  pairingInstructions: string;
  searchingPairable: string;
  noPairableFound: string;
  pairingSystemHelp: string;
  systemBluetoothSettings: string;

  // Feedback
  feedbackDisconnected: (name: string) => string;
  feedbackConnected: (name: string) => string;
  feedbackConnecting: (name: string) => string;
  feedbackUnpaired: (name: string) => string;
  feedbackUnpairIncomplete: (name: string) => string;
  feedbackPaired: (name: string) => string;

  // Settings
  settingsSectionHeading: string;
  languageLabel: string;
  popupPositionLabel: string;
  positionBottomCenter: string;
  positionBottomRight: string;
  proximityRangeLabel: string;
  proximityClose: string;
  proximityBalanced: string;
  proximityFar: string;
  autoDismissLabel: string;
  secondsShort: (secs: number) => string;
  lockModelLabel: string;
  lockModelHint: (name: string) => string;
  launchAtStartupLabel: string;
  launchAtStartupHint: string;
  versionLabel: (version: string) => string;
  openGithubAria: string;
}

const ZH_CN: Messages = {
  appName: "PodsPal",
  devicesTitle: "设备管理",
  settingsTitle: "设置",
  back: "返回",
  closePanel: "收起面板",
  dismissPopup: "关闭弹窗",
  closeNotice: "关闭提示",
  retryBluetooth: "重试蓝牙监听",
  refreshBattery: "刷新电量",

  statusActive: "蓝牙监听中",
  statusBluetoothOff: "蓝牙已关闭",
  statusUnavailable: "未检测到蓝牙",
  statusError: "监听异常",
  alertBluetoothOff: "请开启 Windows 蓝牙以监听与管理耳机",
  alertUnavailable: "未发现可用蓝牙适配器",
  genericError: "操作未能完成，请重试",

  leftEar: "左耳",
  rightEar: "右耳",
  chargingCase: "充电盒",
  caseBadge: "盒",
  headphoneBattery: "耳机电量",
  batteryWord: "电量",
  cachedBatteryWord: "上次记录电量",
  cachedCaseTooltip: "上次开盖时记录的充电盒电量",
  chargingWord: "充电中",
  bluetoothConnected: "蓝牙已连接",
  bleBatterySyncing: "BLE 电量同步中",
  ready: "已就绪",
  connectedSyncHint: "蓝牙已连接 · 正在等待耳机电量广播（开盖可立即刷新）",

  connect: "连接",
  disconnect: "断开",
  tryConnect: "尝试连接",
  manageDevices: "管理设备",
  goToPair: "去配对",
  pair: "配对",
  confirmRemove: "确认移除",
  removeAria: (name) => `移除 ${name}`,

  volumeLabel: "音量",
  muteVolume: "静音",
  unmuteVolume: "取消静音",
  volumeUnavailable: "无可用音频输出设备",

  noPairedTitle: "暂未配对耳机",
  noPairedSubtitle:
    "配对 AirPods、Beats 或其他蓝牙耳机后，连接或开盖即可自动显示液态玻璃电量卡片。",
  notNearbyTitle: "耳机未在附近",
  notNearbyBoundApple: (name) =>
    `已绑定「${name}」，靠近电脑并打开充电盒盖即可显示电量。`,
  notNearbyBoundGeneric: (name) =>
    `已绑定「${name}」，连接耳机后即可自动显示状态与电量。`,
  notNearbyFallback: "靠近电脑开盖或连接蓝牙耳机即可显示电量。",

  pairedHeadphones: "已配对耳机",
  pairNewHeadphones: "配对新耳机",
  hideScan: "收起扫描",
  connected: "已连接",
  connectedWithBattery: (level) => `已连接 · ${level}%`,
  pairedNotConnected: "已配对 · 未连接",
  noPairedDevicesHint:
    "当前电脑还没有已配对的蓝牙耳机，支持 AirPods、Beats 及其他常见品牌。",
  scanPairingTitle: "扫描配对模式设备",
  rescan: "重新扫描",
  pairingInstructions:
    "将耳机置于配对模式（如 AirPods 开盖长按背面按钮至白灯闪烁，或其他耳机长按电源键）。",
  searchingPairable: "正在搜索附近可配对设备…",
  noPairableFound: "暂未发现可配对设备，确认白灯闪烁后点击右上角重新扫描。",
  pairingSystemHelp: "配对遇到系统验证？",
  systemBluetoothSettings: "系统蓝牙设置",

  feedbackDisconnected: (name) => `已断开「${name}」`,
  feedbackConnected: (name) => `已连接「${name}」`,
  feedbackConnecting: (name) => `已向「${name}」发起连接`,
  feedbackUnpaired: (name) => `已移除「${name}」配对记录`,
  feedbackUnpairIncomplete: (name) =>
    `未能从系统完全移除「${name}」，可前往系统蓝牙设置手动删除`,
  feedbackPaired: (name) => `已成功配对「${name}」`,

  settingsSectionHeading: "弹窗与感应设置",
  languageLabel: "语言 / Language",
  popupPositionLabel: "弹窗位置",
  positionBottomCenter: "底部居中",
  positionBottomRight: "右下角",
  proximityRangeLabel: "防误弹感应距离",
  proximityClose: "近距离",
  proximityBalanced: "标准",
  proximityFar: "远距离",
  autoDismissLabel: "自动消失时长",
  secondsShort: (secs) => `${secs} 秒`,
  lockModelLabel: "仅响应当前机型",
  lockModelHint: (name) => `仅关注 ${name}`,
  launchAtStartupLabel: "开机自动启动",
  launchAtStartupHint: "登录后静默驻留托盘",
  versionLabel: (version) => `版本 v${version}`,
  openGithubAria: "在浏览器打开 GitHub 项目主页",
};

const EN: Messages = {
  appName: "PodsPal",
  devicesTitle: "Devices",
  settingsTitle: "Settings",
  back: "Back",
  closePanel: "Close panel",
  dismissPopup: "Dismiss popup",
  closeNotice: "Dismiss notice",
  retryBluetooth: "Retry Bluetooth watcher",
  refreshBattery: "Refresh battery",

  statusActive: "BLE Active",
  statusBluetoothOff: "Bluetooth Off",
  statusUnavailable: "No Bluetooth",
  statusError: "Watcher Error",
  alertBluetoothOff: "Turn on Windows Bluetooth to monitor and manage headphones",
  alertUnavailable: "No Bluetooth adapter detected",
  genericError: "Action failed. Please try again.",

  leftEar: "Left",
  rightEar: "Right",
  chargingCase: "Case",
  caseBadge: "C",
  headphoneBattery: "Battery",
  batteryWord: "battery",
  cachedBatteryWord: "last recorded battery",
  cachedCaseTooltip: "Last recorded case battery when lid was open",
  chargingWord: "charging",
  bluetoothConnected: "Bluetooth Connected",
  bleBatterySyncing: "Syncing BLE battery",
  ready: "Ready",
  connectedSyncHint:
    "Bluetooth connected · Waiting for battery broadcast (open case to refresh)",

  connect: "Connect",
  disconnect: "Disconnect",
  tryConnect: "Connect",
  manageDevices: "Manage Devices",
  goToPair: "Pair Now",
  pair: "Pair",
  confirmRemove: "Confirm",
  removeAria: (name) => `Remove ${name}`,

  volumeLabel: "Volume",
  muteVolume: "Mute",
  unmuteVolume: "Unmute",
  volumeUnavailable: "No audio output",

  noPairedTitle: "No Headphones Paired",
  noPairedSubtitle:
    "Pair AirPods, Beats, or any Bluetooth headphones to show Liquid Glass battery cards on connect or lid open.",
  notNearbyTitle: "Headphones Not Nearby",
  notNearbyBoundApple: (name) =>
    `"${name}" is paired. Bring it close and open the case to view battery.`,
  notNearbyBoundGeneric: (name) =>
    `"${name}" is paired. Connect your headphones to view live status and battery.`,
  notNearbyFallback:
    "Open your AirPods case nearby or connect Bluetooth headphones to view battery.",

  pairedHeadphones: "Paired Headphones",
  pairNewHeadphones: "Pair New",
  hideScan: "Hide Scan",
  connected: "Connected",
  connectedWithBattery: (level) => `Connected · ${level}%`,
  pairedNotConnected: "Paired · Disconnected",
  noPairedDevicesHint:
    "No paired Bluetooth headphones yet. Supports AirPods, Beats, and all standard Bluetooth audio.",
  scanPairingTitle: "Scan Pairing Devices",
  rescan: "Rescan",
  pairingInstructions:
    "Put headphones in pairing mode (e.g. open AirPods case and hold the back button until white LED flashes).",
  searchingPairable: "Searching for pairable devices…",
  noPairableFound:
    "No pairable devices found. Confirm pairing mode is active and click Rescan.",
  pairingSystemHelp: "Need Windows pairing prompt?",
  systemBluetoothSettings: "Bluetooth Settings",

  feedbackDisconnected: (name) => `Disconnected "${name}"`,
  feedbackConnected: (name) => `Connected "${name}"`,
  feedbackConnecting: (name) => `Connecting to "${name}"…`,
  feedbackUnpaired: (name) => `Removed "${name}"`,
  feedbackUnpairIncomplete: (name) =>
    `Could not fully remove "${name}". Remove it in Windows Bluetooth Settings.`,
  feedbackPaired: (name) => `Paired "${name}"`,

  settingsSectionHeading: "Popup & Preferences",
  languageLabel: "Language / 语言",
  popupPositionLabel: "Popup Position",
  positionBottomCenter: "Bottom Center",
  positionBottomRight: "Bottom Right",
  proximityRangeLabel: "Proximity Range",
  proximityClose: "Close",
  proximityBalanced: "Balanced",
  proximityFar: "Far",
  autoDismissLabel: "Auto-dismiss",
  secondsShort: (secs) => `${secs}s`,
  lockModelLabel: "Lock to Current Model",
  lockModelHint: (name) => `Only track ${name}`,
  launchAtStartupLabel: "Launch at Startup",
  launchAtStartupHint: "Start silently in system tray",
  versionLabel: (version) => `Version v${version}`,
  openGithubAria: "Open GitHub repository in browser",
};

export const LANGUAGE_OPTIONS: Array<{ value: AppLanguage; label: string }> = [
  { value: "zh-CN", label: "中文" },
  { value: "en", label: "English" },
];

export function getMessages(language: AppLanguage = "zh-CN"): Messages {
  return language === "en" ? EN : ZH_CN;
}
