import { Glass } from "glisse";
import { Zap } from "lucide-react";

import {
  formatBatteryLevel,
  getBatteryRingColor,
  getBatteryTone,
} from "../lib/battery";
import { getMessages } from "../lib/i18n";
import type { AppLanguage, BatteryReading } from "../types/pods";

interface BatteryCapsuleProps {
  label: string;
  badge: string;
  reading: BatteryReading;
  cached?: boolean;
  language?: AppLanguage;
}

const RADIUS = 11;
const CIRCUMFERENCE = 2 * Math.PI * RADIUS;

export function BatteryCapsule({
  label,
  badge,
  reading,
  cached = false,
  language = "zh-CN",
}: BatteryCapsuleProps) {
  const t = getMessages(language);
  const isCached = cached && reading.level !== null;
  const tone = getBatteryTone(reading);
  const ringColor = getBatteryRingColor(tone);
  const pct = reading.level ?? 0;
  const dashOffset = CIRCUMFERENCE * (1 - Math.max(0, Math.min(100, pct)) / 100);

  return (
    <Glass
      variant="clear"
      className={`battery-capsule ${isCached ? "cached" : ""}`}
      title={isCached ? t.cachedCaseTooltip : undefined}
      aria-label={`${label} ${isCached ? t.cachedBatteryWord : t.batteryWord} ${formatBatteryLevel(reading.level)}${reading.charging ? ` ${t.chargingWord}` : ""}`}
    >
      <div className="battery-ring-wrap">
        <svg className="battery-ring-svg" width="28" height="28" viewBox="0 0 28 28">
          <circle
            cx="14"
            cy="14"
            r={RADIUS}
            fill="none"
            stroke="rgba(142, 142, 147, 0.22)"
            strokeWidth="2.8"
          />
          {reading.level !== null && (
            <circle
              cx="14"
              cy="14"
              r={RADIUS}
              fill="none"
              stroke={ringColor}
              strokeOpacity={isCached ? 0.55 : 1}
              strokeWidth="2.8"
              strokeLinecap="round"
              strokeDasharray={CIRCUMFERENCE}
              strokeDashoffset={dashOffset}
              style={{ transition: "stroke-dashoffset 320ms ease, stroke 240ms ease" }}
            />
          )}
        </svg>
        <span className="battery-ring-center">
          {reading.charging ? (
            <Zap size={11} strokeWidth={2.6} fill="#34C759" color="#34C759" />
          ) : (
            badge
          )}
        </span>
      </div>

      <div className="battery-meta">
        <span className="battery-label">{label}</span>
        <span
          className={`battery-value ${tone === "low" ? "low" : ""} ${
            tone === "unavailable" ? "unavailable" : ""
          }`}
        >
          {formatBatteryLevel(reading.level)}
        </span>
      </div>
    </Glass>
  );
}
