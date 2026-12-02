import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { PanelView } from "./PanelView";

const mockUpdateSettings = vi.fn(async (s) => s);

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
    .mockResolvedValue([{ modelId: 0x2420, name: "洋的AirPods Pro" }]),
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
  hidePanelWindow: vi.fn().mockResolvedValue(undefined),
  restartBleWatcher: vi.fn().mockResolvedValue({ status: "active" }),
  subscribeEvent: vi.fn().mockResolvedValue(() => {}),
}));

describe("PanelView", () => {
  it("renders paired empty state without demo controls or transparency toggle", async () => {
    render(<PanelView />);

    expect(await screen.findByText("PodsPal")).toBeInTheDocument();
    expect(screen.getByText("蓝牙监听中")).toBeInTheDocument();
    expect(screen.getByText("未检测到已配对耳机")).toBeInTheDocument();
    expect(screen.getByText(/洋的AirPods Pro/)).toBeInTheDocument();
    expect(screen.queryByText("液态玻璃弹窗预览")).not.toBeInTheDocument();
    expect(screen.queryByText("桌面 Acrylic 穿透")).not.toBeInTheDocument();
  });

  it("persists switch toggles via updateSettings", async () => {
    render(<PanelView />);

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
