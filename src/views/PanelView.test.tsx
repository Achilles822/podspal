import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { PanelView } from "./PanelView";

const mockGetPaired = vi.fn();
const mockUpdateSettings = vi.fn(async (s) => s);
const mockConnect = vi.fn(async () => [
  { mac: "40B3FA12093A", modelId: 0x2420, name: "洋的AirPods Pro", connected: true },
]);
const mockDisconnect = vi.fn(async () => [
  { mac: "40B3FA12093A", modelId: 0x2420, name: "洋的AirPods Pro", connected: false },
]);
const mockUnpair = vi.fn(async () => []);
const mockScan = vi.fn(async () => [
  { id: "bt-1", name: "AirPods 4", isAppleAudio: true },
]);
const mockPair = vi.fn(async () => [
  { mac: "AA11BB22CC33", modelId: 0x1920, name: "AirPods 4", connected: true },
]);

vi.mock("../lib/tauri", () => ({
  EVENTS: {
    STATE_UPDATED: "pods://state-updated",
    POPUP_TRIGGER: "pods://popup-trigger",
    ADAPTER_STATUS: "pods://adapter-status",
    PAIRED_UPDATED: "pods://paired-updated",
  },
  getSnapshot: vi.fn().mockResolvedValue(null),
  getPairedDevices: () => mockGetPaired(),
  getAdapterStatus: vi.fn().mockResolvedValue({ status: "active" }),
  getSettings: vi.fn().mockResolvedValue({
    popupPosition: "bottom-center",
    popupDurationSecs: 5,
    rssiThreshold: -65,
    cooldownSecs: 15,
    lockedModelId: null,
    launchAtStartup: false,
  }),
  updateSettings: (settings: unknown) => mockUpdateSettings(settings),
  connectBluetoothDevice: () => mockConnect(),
  disconnectBluetoothDevice: () => mockDisconnect(),
  unpairBluetoothDevice: () => mockUnpair(),
  scanPairableDevices: () => mockScan(),
  pairBluetoothDevice: () => mockPair(),
  openBluetoothSettings: vi.fn().mockResolvedValue(undefined),
  hidePanelWindow: vi.fn().mockResolvedValue(undefined),
  restartBleWatcher: vi.fn().mockResolvedValue({ status: "active" }),
  subscribeEvent: vi.fn().mockResolvedValue(() => {}),
}));

describe("PanelView", () => {
  beforeEach(() => {
    vi.clearAllMocks();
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
    });
  });

  it("shows '耳机未在附近' on home and navigates via top-right device & settings icons", async () => {
    mockGetPaired.mockResolvedValue([
      {
        mac: "40B3FA12093A",
        modelId: 0x2420,
        name: "洋的AirPods Pro",
        connected: false,
      },
    ]);
    render(<PanelView />);

    expect(await screen.findByText("耳机未在附近")).toBeInTheDocument();

    // Open Device Management via top-right icon
    fireEvent.click(screen.getByRole("button", { name: "设备管理" }));
    expect(await screen.findByText("已配对耳机")).toBeInTheDocument();
    expect(screen.getByText("洋的AirPods Pro")).toBeInTheDocument();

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
  });
});
