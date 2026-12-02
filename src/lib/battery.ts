import type { BatteryReading, PodsSnapshot } from "../types/pods";

export type BatteryTone = "normal" | "charging" | "low" | "unavailable";

export function formatBatteryLevel(level: number | null): string {
  if (level === null || Number.isNaN(level)) {
    return "--";
  }
  const clamped = Math.max(0, Math.min(100, Math.round(level)));
  return `${clamped}%`;
}

export function getBatteryTone(reading: BatteryReading): BatteryTone {
  if (reading.level === null) {
    return "unavailable";
  }
  if (reading.charging) {
    return "charging";
  }
  if (reading.level <= 20) {
    return "low";
  }
  return "normal";
}

export function getBatteryRingColor(tone: BatteryTone): string {
  switch (tone) {
    case "charging":
      return "#34C759";
    case "low":
      return "#FF453A";
    case "normal":
      return "#30D158";
    case "unavailable":
      return "rgba(142, 142, 147, 0.35)";
  }
}

export function formatRssiLabel(rssi: number): string {
  if (rssi >= -55) return `信号极近 (${rssi} dBm)`;
  if (rssi >= -68) return `信号良好 (${rssi} dBm)`;
  return `信号较远 (${rssi} dBm)`;
}

export function formatRelativeTime(lastSeenMs: number, nowMs: number): string {
  const diffSec = Math.max(0, Math.floor((nowMs - lastSeenMs) / 1000));
  if (diffSec < 5) return "刚刚更新";
  if (diffSec < 60) return `${diffSec} 秒前`;
  const mins = Math.floor(diffSec / 60);
  if (mins < 60) return `${mins} 分钟前`;
  return `${Math.floor(mins / 60)} 小时前`;
}

export function hasAnyBatteryData(snapshot: PodsSnapshot): boolean {
  return (
    snapshot.left.level !== null ||
    snapshot.right.level !== null ||
    snapshot.case.level !== null
  );
}
