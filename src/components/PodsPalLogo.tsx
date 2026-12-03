import { useId } from "react";

interface PodsPalLogoProps {
  size?: number;
  className?: string;
}

/**
 * Unified PodsPal "Obsidian Titanium" brand mark — matches `src-tauri/icons/icon.ico`
 * and system tray icon 1:1.
 */
export function PodsPalLogo({ size = 26, className = "brand-logo" }: PodsPalLogoProps) {
  const uid = useId().replace(/:/g, "");

  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 128 128"
      fill="none"
      className={className}
      aria-hidden="true"
    >
      <defs>
        <linearGradient
          id={`${uid}_bg`}
          x1="14"
          y1="8"
          x2="114"
          y2="122"
          gradientUnits="userSpaceOnUse"
        >
          <stop offset="0%" stopColor="#334155" />
          <stop offset="42%" stopColor="#1E293B" />
          <stop offset="100%" stopColor="#090D16" />
        </linearGradient>
        <radialGradient id={`${uid}_orb`} cx="28%" cy="18%" r="65%">
          <stop offset="0%" stopColor="#38BDF8" stopOpacity="0.34" />
          <stop offset="55%" stopColor="#6366F1" stopOpacity="0.1" />
          <stop offset="100%" stopColor="#000000" stopOpacity="0" />
        </radialGradient>
        <linearGradient
          id={`${uid}_rim`}
          x1="16"
          y1="6"
          x2="112"
          y2="122"
          gradientUnits="userSpaceOnUse"
        >
          <stop offset="0%" stopColor="#E2E8F0" stopOpacity="0.62" />
          <stop offset="50%" stopColor="#64748B" stopOpacity="0.22" />
          <stop offset="100%" stopColor="#38BDF8" stopOpacity="0.5" />
        </linearGradient>
        <linearGradient
          id={`${uid}_pearl`}
          x1="30"
          y1="28"
          x2="96"
          y2="100"
          gradientUnits="userSpaceOnUse"
        >
          <stop offset="0%" stopColor="#FFFFFF" />
          <stop offset="62%" stopColor="#E2E8F0" />
          <stop offset="100%" stopColor="#94A3B8" />
        </linearGradient>
        <filter id={`${uid}_sh`} x="-15%" y="-10%" width="130%" height="135%">
          <feDropShadow
            dx="0"
            dy="6"
            stdDeviation="5"
            floodColor="#000000"
            floodOpacity="0.55"
          />
        </filter>
      </defs>

      <rect x="6" y="6" width="116" height="116" rx="28" fill={`url(#${uid}_bg)`} />
      <rect x="6" y="6" width="116" height="116" rx="28" fill={`url(#${uid}_orb)`} />
      <rect
        x="7.5"
        y="7.5"
        width="113"
        height="113"
        rx="26.5"
        stroke={`url(#${uid}_rim)`}
        strokeWidth="2.2"
      />

      {/* Top-right emerald live indicator */}
      <circle cx="96" cy="30" r="8.5" fill="#34D399" opacity="0.25" />
      <circle cx="96" cy="30" r="4.5" fill="#34D399" />

      <g filter={`url(#${uid}_sh)`}>
        {/* Left Silver-White Pod */}
        <path
          d="M30 48 C30 35 40 29 50 31.5 C57 33 59.5 39.5 58.5 48 C57.8 54 55.6 58 55 64 L53 94 C52.8 96.8 50.5 98.5 47.6 98.5 C44.7 98.5 42.8 96.7 42.6 94 L42 65 C35 63 30 56 30 48 Z"
          fill={`url(#${uid}_pearl)`}
        />
        <ellipse
          cx="29.5"
          cy="49"
          rx="6"
          ry="10"
          transform="rotate(-12 29.5 49)"
          fill="#F8FAFC"
        />
        <rect
          x="42.5"
          y="42.5"
          width="7"
          height="3.6"
          rx="1.8"
          fill="#0F172A"
          opacity="0.88"
        />
        <rect x="43.8" y="93.8" width="7.8" height="4" rx="2" fill="#64748B" />

        {/* Right Silver-White Pod */}
        <path
          d="M98 48 C98 35 88 29 78 31.5 C71 33 68.5 39.5 69.5 48 C70.2 54 72.4 58 73 64 L75 94 C75.2 96.8 77.5 98.5 80.4 98.5 C83.3 98.5 85.2 96.7 85.4 94 L86 65 C93 63 98 56 98 48 Z"
          fill={`url(#${uid}_pearl)`}
        />
        <ellipse
          cx="98.5"
          cy="49"
          rx="6"
          ry="10"
          transform="rotate(12 98.5 49)"
          fill="#F8FAFC"
        />
        <rect
          x="78.5"
          y="42.5"
          width="7"
          height="3.6"
          rx="1.8"
          fill="#0F172A"
          opacity="0.88"
        />
        <rect x="76.4" y="93.8" width="7.8" height="4" rx="2" fill="#64748B" />
      </g>
    </svg>
  );
}
