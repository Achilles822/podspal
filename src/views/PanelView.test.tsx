import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { PanelView } from "./PanelView";

const mockTriggerDemo = vi.fn().mockResolvedValue(undefined);
const mockUpdateSettings = vi.fn(async (s) => s);

vi.mock("../lib/tauri", () => ({
  EVENTS: {
    STATE_UPDATED: "pods://state-updated",
    POPUP_TRIGGER: "pods://popup-trigger",
    ADAPTER_STATUS: "pods://adapter-status",
    VIBRANCY_CHANGED: "pods://vibrancy-changed",
  },
  getSnapshot: vi.fn().mockResolvedValue(null),
  getAdapterStatus: vi.fn().mockResolvedValue({ status: "active" }),
  getSettings: vi.fn().mockResolvedValue({
    popupPosition: "bottom-center",
    popupDurationSecs: 5,
    rssiThreshold: -65,
    cooldownSecs: 8,
    lockedModelId: null,
    enableAcrylic: true,
    launchAtStartup: false,
  }),
  getVibrancyState: vi.fn().mockResolvedValue(true),
  updateSettings: (settings: unknown) => mockUpdateSettings(settings),
  triggerDemoPopup: (modelKey: string) => mockTriggerDemo(modelKey),
  hidePanelWindow: vi.fn().mockResolvedValue(undefined),
  restartBleWatcher: vi.fn().mockResolvedValue({ status: "active" }),
  subscribeEvent: vi.fn().mockResolvedValue(() => {}),
}));

describe("PanelView", () => {
  it("renders empty state and triggers demo popup on click", async () => {
    render(<PanelView />);

    expect(await screen.findByText("PodsPal")).toBeInTheDocument();
    expect(screen.getByText("蓝牙监听中")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "预览开盖弹窗" }));
    await waitFor(() => {
      expect(mockTriggerDemo).toHaveBeenCalledWith("airpods-pro-2");
    });

    fireEvent.click(screen.getByRole("button", { name: "AirPods Max" }));
    await waitFor(() => {
      expect(mockTriggerDemo).toHaveBeenCalledWith("airpods-max");
    });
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
