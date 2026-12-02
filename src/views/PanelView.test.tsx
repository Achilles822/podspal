import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { PanelView } from "./PanelView";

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
  { mac: "40B3FA12093A", modelId: 0x2420, name: "洋的AirPods Pro", connected: false },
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
  getPairedDevices: vi
    .fn()
    .mockResolvedValue([
      {
        mac: "40B3FA12093A",
        modelId: 0x2420,
        name: "洋的AirPods Pro",
        connected: false,
      },
    ]),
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
  it("lists paired devices and supports connect, disconnect, and pairing scan", async () => {
    render(<PanelView />);

    expect(await screen.findByText("洋的AirPods Pro")).toBeInTheDocument();
    expect(screen.getByText("已配对 · 未连接")).toBeInTheDocument();

    // Connect paired device
    fireEvent.click(screen.getByRole("button", { name: "连接" }));
    await waitFor(() => {
      expect(mockConnect).toHaveBeenCalledTimes(1);
      expect(screen.getByText("已连接")).toBeInTheDocument();
    });

    // Disconnect paired device
    fireEvent.click(screen.getByRole("button", { name: "断开" }));
    await waitFor(() => {
      expect(mockDisconnect).toHaveBeenCalledTimes(1);
    });

    // Open pairing scanner and pair discovered headset
    fireEvent.click(screen.getByRole("button", { name: "配对新耳机" }));
    expect(await screen.findByText("AirPods 4")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "配对" }));
    await waitFor(() => {
      expect(mockPair).toHaveBeenCalledTimes(1);
    });
  });

  it("switches to settings tab and persists switch toggles", async () => {
    render(<PanelView />);

    await screen.findByText("PodsPal");
    fireEvent.click(screen.getByRole("radio", { name: "设置" }));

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
