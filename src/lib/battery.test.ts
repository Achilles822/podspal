import { describe, expect, it } from "vitest";

import {
  formatBatteryLevel,
  formatRelativeTime,
  formatRssiLabel,
  getBatteryRingColor,
  getBatteryTone,
} from "./battery";

describe("battery helpers", () => {
  it("formats battery percentages and unavailable readings", () => {
    expect(formatBatteryLevel(90)).toBe("90%");
    expect(formatBatteryLevel(0)).toBe("0%");
    expect(formatBatteryLevel(120)).toBe("100%");
    expect(formatBatteryLevel(null)).toBe("--");
  });

  it("classifies charging, low, normal, and unavailable tones", () => {
    expect(getBatteryTone({ level: 15, charging: true })).toBe("charging");
    expect(getBatteryTone({ level: 20, charging: false })).toBe("low");
    expect(getBatteryTone({ level: 80, charging: false })).toBe("normal");
    expect(getBatteryTone({ level: null, charging: false })).toBe("unavailable");
  });

  it("maps tones to distinct ring colors", () => {
    expect(getBatteryRingColor("low")).toBe("#FF453A");
    expect(getBatteryRingColor("charging")).toBe("#34C759");
  });

  it("formats RSSI and relative timestamps", () => {
    expect(formatRssiLabel(-48)).toContain("极近");
    expect(formatRssiLabel(-64)).toContain("良好");
    expect(formatRssiLabel(-76)).toContain("较远");

    expect(formatRelativeTime(10_000, 12_000)).toBe("刚刚更新");
    expect(formatRelativeTime(10_000, 35_000)).toBe("25 秒前");
    expect(formatRelativeTime(0, 125_000)).toBe("2 分钟前");

    expect(formatRssiLabel(-48, "en")).toContain("Very close");
    expect(formatRssiLabel(-64, "en")).toContain("Good signal");
    expect(formatRssiLabel(-76, "en")).toContain("Far");
    expect(formatRelativeTime(10_000, 12_000, "en")).toBe("Just now");
    expect(formatRelativeTime(10_000, 35_000, "en")).toBe("25s ago");
    expect(formatRelativeTime(0, 125_000, "en")).toBe("2m ago");
  });
});
