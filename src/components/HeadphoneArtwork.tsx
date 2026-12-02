import type { HeadphoneCategory } from "../types/pods";

interface HeadphoneArtworkProps {
  category: HeadphoneCategory;
  accentHex?: string;
  compact?: boolean;
}

export function HeadphoneArtwork({
  category,
  accentHex = "#5AC8FA",
  compact = false,
}: HeadphoneArtworkProps) {
  const height = compact ? 56 : 74;

  if (category === "air-pods-max" || category === "beats-over-ear") {
    const isBeats = category === "beats-over-ear";
    return (
      <svg
        className="artwork-svg"
        style={{ height }}
        viewBox="0 0 140 100"
        fill="none"
        aria-label={isBeats ? "Beats Over-Ear" : "AirPods Max"}
      >
        <defs>
          <linearGradient id="max-cup" x1="0" y1="0" x2="1" y2="1">
            <stop offset="0%" stopColor="#FFFFFF" />
            <stop offset="55%" stopColor="#DCE3EE" />
            <stop offset="100%" stopColor="#AAB6C8" />
          </linearGradient>
          <linearGradient id="max-band" x1="0" y1="0" x2="1" y2="0">
            <stop offset="0%" stopColor="#C4CEDE" />
            <stop offset="50%" stopColor={accentHex} stopOpacity="0.85" />
            <stop offset="100%" stopColor="#C4CEDE" />
          </linearGradient>
        </defs>
        {/* Headband arch */}
        <path
          d="M34 52 C34 18, 106 18, 106 52"
          stroke="url(#max-band)"
          strokeWidth="8"
          strokeLinecap="round"
        />
        <path
          d="M40 50 C40 24, 100 24, 100 50"
          stroke="rgba(255,255,255,0.65)"
          strokeWidth="2.5"
          strokeLinecap="round"
        />
        {/* Telescoping arms */}
        <line x1="34" y1="48" x2="34" y2="62" stroke="#D8E0EC" strokeWidth="3.5" strokeLinecap="round" />
        <line x1="106" y1="48" x2="106" y2="62" stroke="#D8E0EC" strokeWidth="3.5" strokeLinecap="round" />
        {/* Left & Right Ear Cups */}
        <rect x="22" y="54" width="24" height="36" rx="12" fill="url(#max-cup)" />
        <rect x="94" y="54" width="24" height="36" rx="12" fill="url(#max-cup)" />
        {/* Ear cushions */}
        <rect x="42" y="57" width="8" height="30" rx="4" fill="#3A3F4B" opacity="0.72" />
        <rect x="90" y="57" width="8" height="30" rx="4" fill="#3A3F4B" opacity="0.72" />
        {/* Specular highlight */}
        <ellipse cx="30" cy="64" rx="3" ry="7" fill="#FFFFFF" opacity="0.6" />
        <ellipse cx="102" cy="64" rx="3" ry="7" fill="#FFFFFF" opacity="0.6" />
      </svg>
    );
  }

  if (category === "beats-buds") {
    return (
      <svg
        className="artwork-svg"
        style={{ height }}
        viewBox="0 0 170 100"
        fill="none"
        aria-label="Beats Earbuds"
      >
        <defs>
          <linearGradient id="beats-body" x1="0" y1="0" x2="1" y2="1">
            <stop offset="0%" stopColor="#FFFFFF" />
            <stop offset="100%" stopColor={accentHex} />
          </linearGradient>
          <linearGradient id="beats-case" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor="#F5F7FB" />
            <stop offset="100%" stopColor="#CBD4E3" />
          </linearGradient>
        </defs>
        {/* Pebbled Case */}
        <rect x="96" y="34" width="58" height="48" rx="20" fill="url(#beats-case)" />
        <line x1="102" y1="53" x2="148" y2="53" stroke="rgba(0,0,0,0.12)" strokeWidth="1.5" />
        <circle cx="125" cy="62" r="2.5" fill="#34C759" />
        {/* Left & Right Buds */}
        <ellipse cx="38" cy="54" rx="18" ry="16" fill="url(#beats-body)" />
        <circle cx="38" cy="54" r="7" fill="rgba(255,255,255,0.45)" />
        <ellipse cx="72" cy="54" rx="18" ry="16" fill="url(#beats-body)" />
        <circle cx="72" cy="54" r="7" fill="rgba(255,255,255,0.45)" />
      </svg>
    );
  }

  const isPro = category === "air-pods-pro";

  return (
    <svg
      className="artwork-svg"
      style={{ height }}
      viewBox="0 0 180 100"
      fill="none"
      aria-label={isPro ? "AirPods Pro" : "AirPods"}
    >
      <defs>
        <linearGradient id="pod-shell" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0%" stopColor="#FFFFFF" />
          <stop offset="65%" stopColor="#EEF2F8" />
          <stop offset="100%" stopColor="#CED6E3" />
        </linearGradient>
        <linearGradient id="case-shell" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor="#FFFFFF" />
          <stop offset="55%" stopColor="#EFF3F9" />
          <stop offset="100%" stopColor="#CBD4E2" />
        </linearGradient>
      </defs>

      {/* Left AirPod */}
      <g>
        <ellipse cx="36" cy="36" rx={isPro ? 14 : 12} ry={isPro ? 12 : 13} fill="url(#pod-shell)" />
        {isPro && <ellipse cx="24" cy="36" rx="5.5" ry="7.5" fill="#FFFFFF" opacity="0.92" />}
        <rect
          x="36"
          y="42"
          width="8.5"
          height={isPro ? 32 : 39}
          rx="4.25"
          fill="url(#pod-shell)"
        />
        <rect x="33" y="32" width="5" height="3" rx="1.5" fill="#2A2F3A" opacity="0.65" />
        <rect x="37" y={isPro ? 71 : 78} width="6.5" height="2.4" rx="1.2" fill="#A9B4C6" />
      </g>

      {/* Right AirPod */}
      <g>
        <ellipse cx="74" cy="36" rx={isPro ? 14 : 12} ry={isPro ? 12 : 13} fill="url(#pod-shell)" />
        {isPro && <ellipse cx="86" cy="36" rx="5.5" ry="7.5" fill="#FFFFFF" opacity="0.92" />}
        <rect
          x="65.5"
          y="42"
          width="8.5"
          height={isPro ? 32 : 39}
          rx="4.25"
          fill="url(#pod-shell)"
        />
        <rect x="72" y="32" width="5" height="3" rx="1.5" fill="#2A2F3A" opacity="0.65" />
        <rect x="66.5" y={isPro ? 71 : 78} width="6.5" height="2.4" rx="1.2" fill="#A9B4C6" />
      </g>

      {/* Charging Case */}
      <g>
        <rect
          x="104"
          y={isPro ? 28 : 22}
          width={isPro ? 62 : 52}
          height={isPro ? 54 : 60}
          rx="16"
          fill="url(#case-shell)"
        />
        {/* Lid seam */}
        <line
          x1="108"
          y1={isPro ? 44 : 40}
          x2={isPro ? 162 : 152}
          y2={isPro ? 44 : 40}
          stroke="rgba(40, 50, 70, 0.14)"
          strokeWidth="1.4"
        />
        {/* Recessed lip */}
        <rect
          x={isPro ? 127 : 122}
          y={isPro ? 43 : 39}
          width="16"
          height="2.4"
          rx="1.2"
          fill="rgba(40, 50, 70, 0.18)"
        />
        {/* Status LED */}
        <circle
          cx={isPro ? 135 : 130}
          cy={isPro ? 56 : 53}
          r="2.6"
          fill="#34C759"
        />
        <circle
          cx={isPro ? 135 : 130}
          cy={isPro ? 56 : 53}
          r="5"
          fill="#34C759"
          opacity="0.22"
        />
      </g>
    </svg>
  );
}
