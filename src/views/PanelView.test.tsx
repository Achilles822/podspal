import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { PanelView } from "./PanelView";

const mockGetSnapshot = vi.fn().mockResolvedValue(null);
const mockGetAdapterStatus = vi.fn().mockResolvedValue({ status: "active" });
const mockGetPaired = vi.fn();
const mockHidePanelWindow = vi.fn().mockResolvedValue(undefined);
const subscribedHandlers = new Map<string, (payload: unknown) => void>();
const mockUpdateSettings = vi.fn(async (s) => s);
const mockGetVolume = vi.fn(async () => ({
  level: 64,
  muted: false,
  available: true,
}));
const mockSetVolume = vi.fn(async (level: number) => ({
  level,
  muted: false,
  available: true,
}));
const mockSetMute = vi.fn(async (muted: boolean) => ({
  level: 64,
  muted,
  available: true,
}));
const mockConnect = vi.fn(async () => [
  {
    mac: "40B3FA12093A",
    modelId: 0x2420,
    name: "AirPods Pro",
    connected: true,
    isApple: true,
    category: "air-pods-pro",
    batteryLevel: null,
  },
]);
const mockDisconnect = vi.fn(async () => [
  {
    mac: "40B3FA12093A",
    modelId: 0x2420,
    name: "AirPods Pro",
    connected: false,
    isApple: true,
    category: "air-pods-pro",
    batteryLevel: null,
  },
]);
const mockUnpair = vi.fn(async () => []);
const mockScan = vi.fn(async () => [
  { id: "bt-1", name: "AirPods 4", isAppleAudio: true },
]);
const mockPair = vi.fn(async () => [
  {
    mac: "AA11BB22CC33",
    modelId: 0x1920,
    name: "AirPods 4",
    connected: true,
    isApple: true,
    category: "air-pods",
    batteryLevel: null,
  },
]);

vi.mock("../lib/tauri", () => ({
  EVENTS: {
    STATE_UPDATED: "pods://state-updated",
    POPUP_TRIGGER: "pods://popup-trigger",
    ADAPTER_STATUS: "pods://adapter-status",
    PAIRED_UPDATED: "pods://paired-updated",
    SETTINGS_UPDATED: "pods://settings-updated",
    PANEL_TRANSITION: "pods://panel-transition",
  },
  getSnapshot: () => mockGetSnapshot(),
  getPairedDevices: () => mockGetPaired(),
  getAdapterStatus: () => mockGetAdapterStatus(),
  getSettings: vi.fn().mockResolvedValue({
    popupPosition: "bottom-center",
    popupDurationSecs: 5,
    rssiThreshold: -65,
    cooldownSecs: 15,
    lockedModelId: null,
    launchAtStartup: false,
    language: "zh-CN",
  }),
  updateSettings: (settings: unknown) => mockUpdateSettings(settings),
  connectBluetoothDevice: () => mockConnect(),
  disconnectBluetoothDevice: () => mockDisconnect(),
  unpairBluetoothDevice: () => mockUnpair(),
  scanPairableDevices: () => mockScan(),
  pairBluetoothDevice: () => mockPair(),
  refreshBatteryNow: vi.fn().mockResolvedValue([]),
  openBluetoothSettings: vi.fn().mockResolvedValue(undefined),
  getAppVersion: vi.fn().mockResolvedValue("0.1.4"),
  openExternalUrl: vi.fn().mockResolvedValue(undefined),
  getSystemVolume: () => mockGetVolume(),
  setSystemVolume: (level: number) => mockSetVolume(level),
  setSystemMute: (muted: boolean) => mockSetMute(muted),
  hidePanelWindow: () => mockHidePanelWindow(),
  resizePanelHeight: vi.fn().mockResolvedValue(undefined),
  syncWindowTheme: vi.fn().mockResolvedValue(undefined),
  restartBleWatcher: vi.fn().mockResolvedValue({ status: "active" }),
  subscribeEvent: vi.fn(async (event: string, cb: (payload: unknown) => void) => {
    subscribedHandlers.set(event, cb);
    return () => {
      subscribedHandlers.delete(event);
    };
  }),
}));

describe("PanelView", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    subscribedHandlers.clear();
    mockGetSnapshot.mockResolvedValue(null);
    mockGetAdapterStatus.mockResolvedValue({ status: "active" });
    vi.spyOn(window, "focus").mockImplementation(() => {});
  });

  it("shows empty first-run screen with Go-to-Pair CTA when no headphones are paired", async () => {
    mockGetPaired.mockResolvedValue([]);
    render(<PanelView />);

    expect(await screen.findByText("暂未配对耳机")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "去配对" }));

    expect(await screen.findByText("设备管理")).toBeInTheDocument();
    expect(await screen.findByText("AirPods 4")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "配对" }));
    await waitFor(() => {
      expect(mockPair).toHaveBeenCalledTimes(1);
      // Automatically navigates back to Home page after pairing succeeds
      expect(screen.getByRole("slider", { name: "音量" })).toBeInTheDocument();
      expect(screen.getByText("AirPods 4")).toBeInTheDocument();
      expect(screen.getByText("蓝牙已连接")).toBeInTheDocument();
    });
  });

  it("shows '耳机未在附近' on home and navigates via top-right device & settings icons", async () => {
    mockGetPaired.mockResolvedValue([
      {
        mac: "40B3FA12093A",
        modelId: 0x2420,
        name: "AirPods Pro",
        connected: false,
        isApple: true,
        category: "air-pods-pro",
        batteryLevel: null,
      },
    ]);
    render(<PanelView />);

    expect(await screen.findByText("耳机未在附近")).toBeInTheDocument();

    // Open Device Management via top-right icon
    fireEvent.click(screen.getByRole("button", { name: "设备管理" }));
    expect(await screen.findByText("已配对耳机")).toBeInTheDocument();
    expect(screen.getByText("AirPods Pro")).toBeInTheDocument();

    // Connect then disconnect
    fireEvent.click(screen.getByRole("button", { name: "连接" }));
    await waitFor(() => {
      expect(mockConnect).toHaveBeenCalledTimes(1);
      expect(screen.getByText("已连接")).toBeInTheDocument();
    });
    fireEvent.click(screen.getByRole("button", { name: "断开" }));
    await waitFor(() => {
      expect(mockDisconnect).toHaveBeenCalledTimes(1);
    });

    // Open Settings via top-right gear icon
    fireEvent.click(screen.getByRole("button", { name: "设置" }));
    const startupSwitch = await screen.findByRole("switch", {
      name: "开机自动启动",
    });
    fireEvent.click(startupSwitch);
    await waitFor(() => {
      expect(mockUpdateSettings).toHaveBeenCalledWith(
        expect.objectContaining({ launchAtStartup: true })
      );
    });

    // Verify language switcher is at the bottom of Settings and version + GitHub footer is shown
    const settingLabels = Array.from(
      document.querySelectorAll(".settings-card .setting-label")
    ).map((el) => el.textContent);
    expect(settingLabels[settingLabels.length - 1]).toBe("语言 / Language");
    expect(screen.getByText("PodsPal · 版本 v0.1.4")).toBeInTheDocument();
    expect(screen.getByText("github.com/Achilles822/podspal")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "在浏览器打开 GitHub 项目主页" })).toBeInTheDocument();

    // Switch language to English live in Settings
    fireEvent.click(screen.getByRole("radio", { name: "English" }));
    await waitFor(() => {
      expect(mockUpdateSettings).toHaveBeenCalledWith(
        expect.objectContaining({ language: "en" })
      );
      expect(screen.getByText("Popup & Preferences")).toBeInTheDocument();
      expect(screen.getByText("Launch at Startup")).toBeInTheDocument();
    });
  });

  it("renders Glisse volume slider on home and controls volume and mute", async () => {
    mockGetPaired.mockResolvedValue([]);
    render(<PanelView />);

    const slider = await screen.findByRole("slider", { name: "音量" });
    await waitFor(() => {
      expect(slider).toHaveValue("64");
      expect(screen.getByText("64%")).toBeInTheDocument();
    });

    fireEvent.change(slider, { target: { value: "82" } });
    await waitFor(() => {
      expect(mockSetVolume).toHaveBeenCalledWith(82);
      expect(screen.getByText("82%")).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: "静音" }));
    await waitFor(() => {
      expect(mockSetMute).toHaveBeenCalledWith(true);
      expect(screen.getByText("0%")).toBeInTheDocument();
    });
  });

  it("adjusts volume via mouse wheel and ArrowUp/ArrowDown keys while on home", async () => {
    mockGetPaired.mockResolvedValue([]);
    render(<PanelView />);

    await waitFor(() => {
      expect(screen.getByText("64%")).toBeInTheDocument();
    });

    // Wheel up (+2%) -> 66%
    fireEvent.wheel(window, { deltaY: -120 });
    await waitFor(() => {
      expect(mockSetVolume).toHaveBeenCalledWith(66);
      expect(screen.getByText("66%")).toBeInTheDocument();
    });

    // Wheel down (-2%) -> 64%
    fireEvent.wheel(window, { deltaY: 120 });
    await waitFor(() => {
      expect(mockSetVolume).toHaveBeenCalledWith(64);
      expect(screen.getByText("64%")).toBeInTheDocument();
    });

    // ArrowUp (+2%) -> 66%, ArrowDown (-2%) -> 64%
    fireEvent.keyDown(window, { key: "ArrowUp" });
    await waitFor(() => {
      expect(mockSetVolume).toHaveBeenCalledWith(66);
      expect(screen.getByText("66%")).toBeInTheDocument();
    });

    fireEvent.keyDown(window, { key: "ArrowDown" });
    await waitFor(() => {
      expect(mockSetVolume).toHaveBeenCalledWith(64);
      expect(screen.getByText("64%")).toBeInTheDocument();
    });

    // Navigating to Settings disables wheel/arrow volume hijack so scrolling works normally
    fireEvent.click(screen.getByRole("button", { name: "设置" }));
    await screen.findByText("弹窗与感应设置");
    mockSetVolume.mockClear();
    fireEvent.wheel(window, { deltaY: -120 });
    fireEvent.keyDown(window, { key: "ArrowUp" });
    expect(mockSetVolume).not.toHaveBeenCalled();
  });

  it("displays connected headphone card immediately on startup even before first BLE battery frame", async () => {
    mockGetPaired.mockResolvedValue([
      {
        mac: "40B3FA12093A",
        modelId: 0x2420,
        name: "AirPods Pro",
        connected: true,
        isApple: true,
        category: "air-pods-pro",
        batteryLevel: null,
      },
    ]);
    render(<PanelView />);

    expect(await screen.findByText("AirPods Pro")).toBeInTheDocument();
    expect(screen.getByText("蓝牙已连接")).toBeInTheDocument();
    expect(screen.queryByText("耳机未在附近")).not.toBeInTheDocument();
  });

  it("displays third-party Bluetooth headphones with native Windows battery level", async () => {
    mockGetPaired.mockResolvedValue([
      {
        mac: "112233445566",
        modelId: 0,
        name: "WH-1000XM5",
        connected: true,
        isApple: false,
        category: "generic-over-ear",
        batteryLevel: 85,
      },
    ]);
    render(<PanelView />);

    // Home immediately shows connected third-party card with native 85% battery
    expect(await screen.findByText("WH-1000XM5")).toBeInTheDocument();
    expect(screen.getByText("85%")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "设备管理" }));
    expect(await screen.findByText("已配对耳机")).toBeInTheDocument();
    expect(screen.getByText("已连接 · 85%")).toBeInTheDocument();
  });

  it("re-syncs latest snapshot and adapter status when panel window regains focus", async () => {
    mockGetPaired.mockResolvedValue([
      {
        mac: "40B3FA12093A",
        modelId: 0x2420,
        name: "洋的AirPods Pro",
        connected: true,
        isApple: true,
        category: "air-pods-pro",
        batteryLevel: null,
      },
    ]);
    mockGetAdapterStatus.mockResolvedValueOnce({
      status: "error",
      message: "蓝牙监听已中断，正在自动恢复",
    });

    render(<PanelView />);
    expect(await screen.findByText("监听异常")).toBeInTheDocument();

    mockGetAdapterStatus.mockResolvedValue({ status: "active" });
    mockGetSnapshot.mockResolvedValue({
      mac: "40B3FA12093A",
      modelId: 0x2420,
      modelName: "洋的AirPods Pro",
      category: "air-pods-pro",
      isSingleUnit: false,
      left: { level: 90, charging: false },
      right: { level: 90, charging: false },
      case: { level: 30, charging: false },
      caseCached: true,
      lidOpen: false,
      lidCounter: 1,
      accentHex: "#5AC8FA",
      rssi: -48,
      lastSeenMs: Date.now(),
      isLive: true,
    });

    fireEvent.focus(window);

    await waitFor(() => {
      expect(screen.getByText("蓝牙监听中")).toBeInTheDocument();
      expect(screen.getAllByText("90%")).toHaveLength(2);
      expect(screen.getByText("30%")).toBeInTheDocument();
    });
  });

  it("focuses panel viewport on open transition, supports Escape hide, and blocks wheel while closing", async () => {
    mockGetPaired.mockResolvedValue([]);
    render(<PanelView />);

    await waitFor(() => {
      expect(subscribedHandlers.has("pods://panel-transition")).toBe(true);
    });

    const emitTransition = subscribedHandlers.get("pods://panel-transition")!;
    const viewport = document.querySelector(".panel-viewport") as HTMLElement;
    const shell = document.querySelector(".panel-shell") as HTMLElement;

    act(() => {
      emitTransition({ phase: "opening", seq: 7 });
    });
    await waitFor(() => {
      expect(document.activeElement).toBe(viewport);
      expect(shell.classList.contains("is-closing")).toBe(false);
    });

    // Escape key requests hide
    fireEvent.keyDown(window, { key: "Escape" });
    expect(mockHidePanelWindow).toHaveBeenCalledTimes(1);

    // Closing transition marks shell non-interactive and suppresses wheel volume changes
    act(() => {
      emitTransition({ phase: "closing", seq: 8 });
    });
    await waitFor(() => {
      expect(shell.classList.contains("is-closing")).toBe(true);
    });
    mockSetVolume.mockClear();
    fireEvent.wheel(window, { deltaY: -120 });
    expect(mockSetVolume).not.toHaveBeenCalled();
  });
});
