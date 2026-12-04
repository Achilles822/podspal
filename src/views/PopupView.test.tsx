import { act, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { PodsSnapshot } from "../types/pods";
import { PopupView } from "./PopupView";

const listeners = new Map<string, (payload: unknown) => void>();
const mockDismissPopup = vi.fn().mockResolvedValue(undefined);
const mockGetPaired = vi.fn();

vi.mock("../lib/tauri", () => ({
  EVENTS: {
    STATE_UPDATED: "pods://state-updated",
    POPUP_TRIGGER: "pods://popup-trigger",
    ADAPTER_STATUS: "pods://adapter-status",
    PAIRED_UPDATED: "pods://paired-updated",
    SETTINGS_UPDATED: "pods://settings-updated",
  },
  getSnapshot: vi.fn().mockResolvedValue(null),
  getPairedDevices: () => mockGetPaired(),
  getSettings: vi.fn().mockResolvedValue({
    popupPosition: "bottom-right",
    popupDurationSecs: 5,
    rssiThreshold: -75,
    cooldownSecs: 15,
    lockedModelId: null,
    launchAtStartup: false,
    language: "zh-CN",
  }),
  connectBluetoothDevice: vi.fn().mockResolvedValue([]),
  disconnectBluetoothDevice: vi.fn().mockResolvedValue([]),
  dismissPopup: () => mockDismissPopup(),
  subscribeEvent: vi.fn(async (event: string, cb: (payload: unknown) => void) => {
    listeners.set(event, cb);
    return () => {
      listeners.delete(event);
    };
  }),
}));

const sampleSnapshot: PodsSnapshot = {
  mac: "40B3FA120900",
  modelId: 0x2420,
  modelName: "AirPods Pro 2",
  category: "air-pods-pro",
  isSingleUnit: false,
  left: { level: 90, charging: true },
  right: { level: 90, charging: true },
  case: { level: 60, charging: false },
  caseCached: false,
  lidOpen: true,
  lidCounter: 2,
  accentHex: "#5AC8FA",
  rssi: -52,
  lastSeenMs: 1000,
  isLive: true,
};

describe("PopupView", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.clearAllMocks();
    listeners.clear();
    mockGetPaired.mockResolvedValue([]);
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("does not run dismiss countdown while hidden and stays open for full duration on POPUP_TRIGGER", async () => {
    render(<PopupView />);
    await act(async () => {
      await Promise.resolve();
    });

    // Background STATE_UPDATED while hidden must NEVER fire dismissPopup()
    act(() => {
      listeners.get("pods://state-updated")?.(sampleSnapshot);
    });
    act(() => {
      vi.advanceTimersByTime(10_000);
    });
    expect(mockDismissPopup).not.toHaveBeenCalled();

    // Simulate slow Windows Bluetooth enumeration during POPUP_TRIGGER
    let resolvePaired!: (v: unknown[]) => void;
    mockGetPaired.mockReturnValueOnce(
      new Promise((res) => {
        resolvePaired = res;
      })
    );

    act(() => {
      listeners.get("pods://popup-trigger")?.(sampleSnapshot);
    });
    expect(screen.getByText("AirPods Pro 2")).toBeInTheDocument();

    // Even after 2s while getPairedDevices is still pending, popup stays open!
    act(() => {
      vi.advanceTimersByTime(2_000);
    });
    expect(mockDismissPopup).not.toHaveBeenCalled();

    await act(async () => {
      resolvePaired([]);
      await Promise.resolve();
    });

    // Dismisses only after the full 5s duration completes
    act(() => {
      vi.advanceTimersByTime(3_100);
    });
    expect(mockDismissPopup).toHaveBeenCalledTimes(1);
  });
});
