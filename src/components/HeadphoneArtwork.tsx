import { useId } from "react";

import type { HeadphoneCategory } from "../types/pods";

interface HeadphoneArtworkProps {
  category: HeadphoneCategory;
  accentHex?: string;
  compact?: boolean;
}

function BeatsLogo({
  cx,
  cy,
  scale = 0.9,
  color = "#FFFFFF",
}: {
  cx: number;
  cy: number;
  scale?: number;
  color?: string;
}) {
  return (
    <g transform={`translate(${cx},${cy}) scale(${scale})`}>
      <path
        d="M-3.2 -6.8 L-3.2 1.2 M-3.2 1.2 A3.6 3.6 0 1 0 4 1.2 A3.6 3.6 0 1 0 -3.2 1.2"
        stroke={color}
        strokeWidth="1.9"
        strokeLinecap="round"
        strokeLinejoin="round"
        fill="none"
      />
    </g>
  );
}

export function HeadphoneArtwork({
  category,
  compact = false,
}: HeadphoneArtworkProps) {
  const uid = useId().replace(/:/g, "");
  const height = compact ? 60 : 78;

  if (category === "air-pods-max") {
    return (
      <svg
        className="artwork-svg"
        style={{ height }}
        viewBox="0 0 180 124"
        fill="none"
        aria-label="AirPods Max"
      >
        <defs>
          <linearGradient id={`${uid}_cupl`} x1="8%" y1="12%" x2="96%" y2="88%">
            <stop offset="0%" stopColor="#D4DCE8" />
            <stop offset="22%" stopColor="#FFFFFF" />
            <stop offset="52%" stopColor="#E4EAF4" />
            <stop offset="82%" stopColor="#BAC5D8" />
            <stop offset="100%" stopColor="#9CA9BF" />
          </linearGradient>
          <linearGradient id={`${uid}_cupr`} x1="92%" y1="12%" x2="4%" y2="88%">
            <stop offset="0%" stopColor="#D4DCE8" />
            <stop offset="24%" stopColor="#FFFFFF" />
            <stop offset="54%" stopColor="#E4EAF4" />
            <stop offset="84%" stopColor="#BAC5D8" />
            <stop offset="100%" stopColor="#9CA9BF" />
          </linearGradient>
          <linearGradient id={`${uid}_band`} x1="0%" y1="0%" x2="100%" y2="0%">
            <stop offset="0%" stopColor="#BCC7DA" />
            <stop offset="25%" stopColor="#EEF3FA" />
            <stop offset="50%" stopColor="#FFFFFF" />
            <stop offset="75%" stopColor="#E6EDF7" />
            <stop offset="100%" stopColor="#B7C3D6" />
          </linearGradient>
          <linearGradient id={`${uid}_steel`} x1="0%" y1="0%" x2="100%" y2="0%">
            <stop offset="0%" stopColor="#8C99AE" />
            <stop offset="38%" stopColor="#FFFFFF" />
            <stop offset="68%" stopColor="#D7E0EE" />
            <stop offset="100%" stopColor="#8895AA" />
          </linearGradient>
          <linearGradient id={`${uid}_padl`} x1="0%" y1="0%" x2="100%" y2="0%">
            <stop offset="0%" stopColor="#94A1B5" />
            <stop offset="45%" stopColor="#C8D1DF" />
            <stop offset="100%" stopColor="#E3E8F0" />
          </linearGradient>
          <linearGradient id={`${uid}_padr`} x1="100%" y1="0%" x2="0%" y2="0%">
            <stop offset="0%" stopColor="#94A1B5" />
            <stop offset="45%" stopColor="#C8D1DF" />
            <stop offset="100%" stopColor="#E3E8F0" />
          </linearGradient>
          <pattern
            id={`${uid}_mesh`}
            width="4"
            height="4"
            patternUnits="userSpaceOnUse"
          >
            <path
              d="M0 2 L2 0 L4 2 L2 4 Z"
              fill="none"
              stroke="#9AA7BE"
              strokeWidth="0.55"
              opacity="0.65"
            />
          </pattern>
          <linearGradient id={`${uid}_crown`} x1="0%" y1="0%" x2="0%" y2="100%">
            <stop offset="0%" stopColor="#FFFFFF" />
            <stop offset="50%" stopColor="#CBD4E3" />
            <stop offset="100%" stopColor="#8E9BB1" />
          </linearGradient>
          <radialGradient id={`${uid}_sh`} cx="50%" cy="50%" r="50%">
            <stop offset="0%" stopColor="#1E293B" stopOpacity="0.24" />
            <stop offset="100%" stopColor="#1E293B" stopOpacity="0" />
          </radialGradient>
        </defs>

        <ellipse cx="56" cy="113" rx="22" ry="4.8" fill={`url(#${uid}_sh)`} />
        <ellipse cx="124" cy="113" rx="22" ry="4.8" fill={`url(#${uid}_sh)`} />

        <path
          d="M51 39 C53 16, 127 16, 129 39 C116 26, 64 26, 51 39 Z"
          fill="#DDE4F0"
          opacity="0.88"
        />
        <path
          d="M51 39 C53 16, 127 16, 129 39 C116 26, 64 26, 51 39 Z"
          fill={`url(#${uid}_mesh)`}
        />
        <path
          d="M53 38 C66 26, 114 26, 127 38"
          stroke="#FFFFFF"
          strokeWidth="1"
          opacity="0.65"
        />

        <path
          d="M47 47 C46 11, 134 11, 133 47"
          stroke="#A6B3C7"
          strokeWidth="7.6"
          strokeLinecap="round"
        />
        <path
          d="M47 47 C46 11, 134 11, 133 47"
          stroke={`url(#${uid}_band)`}
          strokeWidth="6.2"
          strokeLinecap="round"
        />
        <path
          d="M52 38 C55 16, 125 16, 128 38"
          stroke="#FFFFFF"
          strokeWidth="1.5"
          strokeLinecap="round"
          opacity="0.85"
        />

        <rect x="44.2" y="45" width="5.4" height="19" rx="2.7" fill={`url(#${uid}_steel)`} />
        <rect x="43.5" y="46.5" width="6.8" height="2.4" rx="1.2" fill="#B5C1D4" />
        <rect x="130.4" y="45" width="5.4" height="19" rx="2.7" fill={`url(#${uid}_steel)`} />
        <rect x="129.7" y="46.5" width="6.8" height="2.4" rx="1.2" fill="#B5C1D4" />

        <g transform="translate(131.5, 57) rotate(12)">
          <rect
            x="0"
            y="0"
            width="7.2"
            height="5.2"
            rx="1.8"
            fill={`url(#${uid}_crown)`}
            stroke="rgba(120,134,158,0.55)"
            strokeWidth="0.6"
          />
          <line x1="2.2" y1="0.8" x2="2.2" y2="4.4" stroke="#8592A8" strokeWidth="0.6" />
          <line x1="4.4" y1="0.8" x2="4.4" y2="4.4" stroke="#8592A8" strokeWidth="0.6" />
        </g>

        <g transform="rotate(-5 63 85)">
          <rect
            x="54"
            y="61"
            width="17"
            height="46"
            rx="8.5"
            fill={`url(#${uid}_padl)`}
            stroke="rgba(148,163,184,0.35)"
            strokeWidth="0.7"
          />
          <rect x="65" y="67" width="4.5" height="34" rx="2.2" fill="#7D899E" opacity="0.35" />
        </g>
        <g transform="rotate(5 117 85)">
          <rect
            x="109"
            y="61"
            width="17"
            height="46"
            rx="8.5"
            fill={`url(#${uid}_padr)`}
            stroke="rgba(148,163,184,0.35)"
            strokeWidth="0.7"
          />
          <rect x="110.5" y="67" width="4.5" height="34" rx="2.2" fill="#7D899E" opacity="0.35" />
        </g>

        <g transform="rotate(-5 46 85)">
          <rect
            x="33"
            y="59"
            width="24"
            height="50"
            rx="12"
            fill={`url(#${uid}_cupl)`}
            stroke="rgba(255,255,255,0.88)"
            strokeWidth="0.9"
          />
          <rect
            x="36"
            y="62.5"
            width="18"
            height="43"
            rx="9"
            fill="none"
            stroke="rgba(255,255,255,0.55)"
            strokeWidth="0.8"
          />
          <ellipse cx="40.5" cy="79" rx="2.8" ry="13.5" fill="#FFFFFF" opacity="0.72" />
          <rect x="44" y="99" width="4.5" height="1.8" rx="0.9" fill="#64748B" opacity="0.55" />
        </g>

        <g transform="rotate(5 134 85)">
          <rect
            x="123"
            y="59"
            width="24"
            height="50"
            rx="12"
            fill={`url(#${uid}_cupr)`}
            stroke="rgba(255,255,255,0.88)"
            strokeWidth="0.9"
          />
          <rect
            x="126"
            y="62.5"
            width="18"
            height="43"
            rx="9"
            fill="none"
            stroke="rgba(255,255,255,0.55)"
            strokeWidth="0.8"
          />
          <ellipse cx="139.5" cy="79" rx="2.8" ry="13.5" fill="#FFFFFF" opacity="0.72" />
          <rect x="131.5" y="99" width="4.5" height="1.8" rx="0.9" fill="#64748B" opacity="0.55" />
        </g>
      </svg>
    );
  }

  if (category === "beats-buds") {
    return (
      <svg
        className="artwork-svg"
        style={{ height }}
        viewBox="0 0 220 116"
        fill="none"
        aria-label="Beats Earbuds"
      >
        <defs>
          <radialGradient id={`${uid}_shell`} cx="32%" cy="24%" r="76%">
            <stop offset="0%" stopColor="#FF9FB5" />
            <stop offset="42%" stopColor="#EA5E82" />
            <stop offset="85%" stopColor="#BA385B" />
            <stop offset="100%" stopColor="#8F2442" />
          </radialGradient>
          <linearGradient id={`${uid}_face`} x1="15%" y1="10%" x2="85%" y2="95%">
            <stop offset="0%" stopColor="#FFB4C6" />
            <stop offset="50%" stopColor="#E7587D" />
            <stop offset="100%" stopColor="#B03052" />
          </linearGradient>
          <linearGradient id={`${uid}_wing`} x1="0%" y1="0%" x2="100%" y2="100%">
            <stop offset="0%" stopColor="#F27A99" />
            <stop offset="100%" stopColor="#A62D4D" />
          </linearGradient>
          <radialGradient id={`${uid}_tip`} cx="35%" cy="30%" r="70%">
            <stop offset="0%" stopColor="#FFD4DF" />
            <stop offset="70%" stopColor="#D95376" />
            <stop offset="100%" stopColor="#962846" />
          </radialGradient>
          <linearGradient id={`${uid}_case`} x1="15%" y1="5%" x2="85%" y2="100%">
            <stop offset="0%" stopColor="#FFF5F7" />
            <stop offset="48%" stopColor="#F7DEE5" />
            <stop offset="88%" stopColor="#DFBAC5" />
            <stop offset="100%" stopColor="#C99CA9" />
          </linearGradient>
          <linearGradient id={`${uid}_lid`} x1="50%" y1="0%" x2="50%" y2="100%">
            <stop offset="0%" stopColor="#E2BDC8" />
            <stop offset="100%" stopColor="#FAEBEF" />
          </linearGradient>
          <radialGradient id={`${uid}_sh`} cx="50%" cy="50%" r="50%">
            <stop offset="0%" stopColor="#1E293B" stopOpacity="0.22" />
            <stop offset="100%" stopColor="#1E293B" stopOpacity="0" />
          </radialGradient>
        </defs>

        <ellipse cx="42" cy="96" rx="18" ry="4.5" fill={`url(#${uid}_sh)`} />
        <ellipse cx="88" cy="96" rx="18" ry="4.5" fill={`url(#${uid}_sh)`} />
        <ellipse cx="160" cy="96" rx="39" ry="6.2" fill={`url(#${uid}_sh)`} />

        <g transform="translate(17, 28)">
          <path
            d="M12 31 C4 30, 1 38, 4 44 C7 49, 15 48, 19 43 Z"
            fill={`url(#${uid}_tip)`}
          />
          <path
            d="M18 22 C11 10, 18 2, 30 9 C36 13, 38 19, 34 25 C31 18, 25 14, 21 16 C19 17, 20 20, 22 23 Z"
            fill={`url(#${uid}_wing)`}
            stroke="rgba(255,255,255,0.3)"
            strokeWidth="0.6"
          />
          <path
            d="M12 32 C12 21, 24 16, 34 21 C43 26, 44 41, 35 49 C26 56, 12 48, 12 32 Z"
            fill={`url(#${uid}_shell)`}
            stroke="rgba(255,255,255,0.42)"
            strokeWidth="0.8"
          />
          <rect
            x="19"
            y="25"
            width="16.5"
            height="22"
            rx="8.2"
            transform="rotate(-14 27 36)"
            fill={`url(#${uid}_face)`}
            stroke="rgba(255,255,255,0.38)"
            strokeWidth="0.7"
          />
          <path
            d="M18 27 C21 22, 29 21, 33 25"
            stroke="#FFFFFF"
            strokeWidth="1.6"
            strokeLinecap="round"
            opacity="0.55"
          />
          <BeatsLogo cx={27.5} cy={36.5} scale={0.92} color="#FFFFFF" />
          <rect
            x="17"
            y="45"
            width="4"
            height="1.6"
            rx="0.8"
            transform="rotate(24 17 45)"
            fill="#581326"
            opacity="0.65"
          />
        </g>

        <g transform="translate(113, 28) scale(-1, 1)">
          <path
            d="M12 31 C4 30, 1 38, 4 44 C7 49, 15 48, 19 43 Z"
            fill={`url(#${uid}_tip)`}
          />
          <path
            d="M18 22 C11 10, 18 2, 30 9 C36 13, 38 19, 34 25 C31 18, 25 14, 21 16 C19 17, 20 20, 22 23 Z"
            fill={`url(#${uid}_wing)`}
            stroke="rgba(255,255,255,0.3)"
            strokeWidth="0.6"
          />
          <path
            d="M12 32 C12 21, 24 16, 34 21 C43 26, 44 41, 35 49 C26 56, 12 48, 12 32 Z"
            fill={`url(#${uid}_shell)`}
            stroke="rgba(255,255,255,0.42)"
            strokeWidth="0.8"
          />
          <rect
            x="19"
            y="25"
            width="16.5"
            height="22"
            rx="8.2"
            transform="rotate(-14 27 36)"
            fill={`url(#${uid}_face)`}
            stroke="rgba(255,255,255,0.38)"
            strokeWidth="0.7"
          />
          <path
            d="M18 27 C21 22, 29 21, 33 25"
            stroke="#FFFFFF"
            strokeWidth="1.6"
            strokeLinecap="round"
            opacity="0.55"
          />
          <g transform="scale(-1,1) translate(-55, 0)">
            <BeatsLogo cx={27.5} cy={36.5} scale={0.92} color="#FFFFFF" />
          </g>
          <rect
            x="17"
            y="45"
            width="4"
            height="1.6"
            rx="0.8"
            transform="rotate(24 17 45)"
            fill="#581326"
            opacity="0.65"
          />
        </g>

        <g transform="translate(120, 20)">
          <path
            d="M10 28 C10 10, 22 4, 41 4 C60 4, 72 10, 72 28 L72 34 L10 34 Z"
            fill={`url(#${uid}_lid)`}
            stroke="rgba(255,255,255,0.85)"
            strokeWidth="0.9"
          />
          <path
            d="M15 30 C15 16, 24 11, 41 11 C58 11, 67 16, 67 30 Z"
            fill="#C99CA9"
            opacity="0.55"
          />
          <ellipse cx="29" cy="29.5" rx="9" ry="3.5" fill="#9E6E7C" opacity="0.45" />
          <ellipse cx="53" cy="29.5" rx="9" ry="3.5" fill="#9E6E7C" opacity="0.45" />
          <rect
            x="5"
            y="30"
            width="72"
            height="44"
            rx="20"
            fill={`url(#${uid}_case)`}
            stroke="rgba(255,255,255,0.9)"
            strokeWidth="1"
          />
          <path
            d="M16 32.5 L66 32.5"
            stroke="#FFFFFF"
            strokeWidth="1.8"
            strokeLinecap="round"
            opacity="0.8"
          />
          <BeatsLogo cx={41} cy={48} scale={0.85} color="#C7476B" />
          <circle cx="41" cy="63" r="6" fill="#34C759" opacity="0.22" />
          <circle cx="41" cy="63" r="2.6" fill="#30D158" />
        </g>
      </svg>
    );
  }

  if (category === "beats-over-ear") {
    return (
      <svg
        className="artwork-svg"
        style={{ height }}
        viewBox="0 0 180 124"
        fill="none"
        aria-label="Beats Over-Ear"
      >
        <defs>
          <linearGradient id={`${uid}_arch`} x1="0%" y1="0%" x2="100%" y2="0%">
            <stop offset="0%" stopColor="#A8896C" />
            <stop offset="22%" stopColor="#E5D1BD" />
            <stop offset="50%" stopColor="#F7ECE1" />
            <stop offset="78%" stopColor="#DEC6B0" />
            <stop offset="100%" stopColor="#9E7E61" />
          </linearGradient>
          <linearGradient id={`${uid}_cupl`} x1="0%" y1="10%" x2="100%" y2="90%">
            <stop offset="0%" stopColor="#BFA185" />
            <stop offset="30%" stopColor="#F4E7DA" />
            <stop offset="70%" stopColor="#CFAF91" />
            <stop offset="100%" stopColor="#8F6E52" />
          </linearGradient>
          <linearGradient id={`${uid}_cupr`} x1="100%" y1="10%" x2="0%" y2="90%">
            <stop offset="0%" stopColor="#BFA185" />
            <stop offset="30%" stopColor="#F4E7DA" />
            <stop offset="70%" stopColor="#CFAF91" />
            <stop offset="100%" stopColor="#8F6E52" />
          </linearGradient>
          <linearGradient id={`${uid}_metal`} x1="0%" y1="0%" x2="100%" y2="0%">
            <stop offset="0%" stopColor="#8A7058" />
            <stop offset="45%" stopColor="#FFF5EB" />
            <stop offset="100%" stopColor="#7D6249" />
          </linearGradient>
          <linearGradient id={`${uid}_pad`} x1="0%" y1="0%" x2="100%" y2="100%">
            <stop offset="0%" stopColor="#5C483A" />
            <stop offset="50%" stopColor="#3E2F25" />
            <stop offset="100%" stopColor="#281E17" />
          </linearGradient>
          <radialGradient id={`${uid}_disc`} cx="35%" cy="30%" r="70%">
            <stop offset="0%" stopColor="#FFF7EF" />
            <stop offset="65%" stopColor="#D7BC9F" />
            <stop offset="100%" stopColor="#A68567" />
          </radialGradient>
          <radialGradient id={`${uid}_sh`} cx="50%" cy="50%" r="50%">
            <stop offset="0%" stopColor="#1E293B" stopOpacity="0.25" />
            <stop offset="100%" stopColor="#1E293B" stopOpacity="0" />
          </radialGradient>
        </defs>

        <ellipse cx="57" cy="113" rx="22" ry="4.8" fill={`url(#${uid}_sh)`} />
        <ellipse cx="123" cy="113" rx="22" ry="4.8" fill={`url(#${uid}_sh)`} />

        <path
          d="M55 28 C67 19, 113 19, 125 28 C113 24, 67 24, 55 28 Z"
          fill="#5A4638"
          opacity="0.88"
        />

        <path
          d="M40 68 C37 14, 143 14, 140 68"
          stroke="#9D7D60"
          strokeWidth="11.5"
          strokeLinecap="round"
        />
        <path
          d="M40 68 C37 14, 143 14, 140 68"
          stroke={`url(#${uid}_arch)`}
          strokeWidth="9.6"
          strokeLinecap="round"
        />
        <path
          d="M47 45 C54 19, 126 19, 133 45"
          stroke="#FFFFFF"
          strokeWidth="2"
          strokeLinecap="round"
          opacity="0.65"
        />

        <rect
          x="37"
          y="54"
          width="8.5"
          height="6"
          rx="2"
          transform="rotate(-8 41 57)"
          fill={`url(#${uid}_metal)`}
        />
        <rect
          x="134.5"
          y="54"
          width="8.5"
          height="6"
          rx="2"
          transform="rotate(8 139 57)"
          fill={`url(#${uid}_metal)`}
        />

        <g transform="rotate(-7 62 86)">
          <rect x="52" y="61" width="18" height="47" rx="9" fill={`url(#${uid}_pad)`} />
          <path
            d="M57 67 C55 78, 55 92, 57 102"
            stroke="rgba(255,235,215,0.22)"
            strokeWidth="1.5"
            strokeLinecap="round"
          />
        </g>
        <g transform="rotate(7 118 86)">
          <rect x="110" y="61" width="18" height="47" rx="9" fill={`url(#${uid}_pad)`} />
          <path
            d="M123 67 C125 78, 125 92, 123 102"
            stroke="rgba(255,235,215,0.22)"
            strokeWidth="1.5"
            strokeLinecap="round"
          />
        </g>

        <g transform="rotate(-7 45 86)">
          <ellipse
            cx="45"
            cy="86"
            rx="14"
            ry="23"
            fill={`url(#${uid}_cupl)`}
            stroke="rgba(255,248,240,0.72)"
            strokeWidth="0.9"
          />
          <circle
            cx="43.5"
            cy="86"
            r="8.5"
            fill={`url(#${uid}_disc)`}
            stroke="rgba(255,255,255,0.6)"
            strokeWidth="0.7"
          />
          <BeatsLogo cx={43.5} cy={86.5} scale={0.86} color="#5C432E" />
        </g>

        <g transform="rotate(7 135 86)">
          <ellipse
            cx="135"
            cy="86"
            rx="14"
            ry="23"
            fill={`url(#${uid}_cupr)`}
            stroke="rgba(255,248,240,0.72)"
            strokeWidth="0.9"
          />
          <circle
            cx="136.5"
            cy="86"
            r="8.5"
            fill={`url(#${uid}_disc)`}
            stroke="rgba(255,255,255,0.6)"
            strokeWidth="0.7"
          />
          <BeatsLogo cx={136.5} cy={86.5} scale={0.86} color="#5C432E" />
        </g>
      </svg>
    );
  }

  if (category === "generic-over-ear") {
    return (
      <svg
        className="artwork-svg"
        style={{ height }}
        viewBox="0 0 180 124"
        fill="none"
        aria-label="Bluetooth Over-Ear Headphones"
      >
        <defs>
          <linearGradient id={`${uid}_band`} x1="0%" y1="0%" x2="100%" y2="0%">
            <stop offset="0%" stopColor="#334155" />
            <stop offset="28%" stopColor="#64748B" />
            <stop offset="50%" stopColor="#94A3B8" />
            <stop offset="72%" stopColor="#64748B" />
            <stop offset="100%" stopColor="#334155" />
          </linearGradient>
          <linearGradient id={`${uid}_cupl`} x1="5%" y1="10%" x2="95%" y2="90%">
            <stop offset="0%" stopColor="#475569" />
            <stop offset="32%" stopColor="#94A3B8" />
            <stop offset="72%" stopColor="#475569" />
            <stop offset="100%" stopColor="#1E293B" />
          </linearGradient>
          <linearGradient id={`${uid}_cupr`} x1="95%" y1="10%" x2="5%" y2="90%">
            <stop offset="0%" stopColor="#475569" />
            <stop offset="32%" stopColor="#94A3B8" />
            <stop offset="72%" stopColor="#475569" />
            <stop offset="100%" stopColor="#1E293B" />
          </linearGradient>
          <linearGradient id={`${uid}_yoke`} x1="0%" y1="0%" x2="100%" y2="0%">
            <stop offset="0%" stopColor="#64748B" />
            <stop offset="50%" stopColor="#E2E8F0" />
            <stop offset="100%" stopColor="#475569" />
          </linearGradient>
          <linearGradient id={`${uid}_pad`} x1="0%" y1="0%" x2="100%" y2="100%">
            <stop offset="0%" stopColor="#334155" />
            <stop offset="100%" stopColor="#0F172A" />
          </linearGradient>
          <radialGradient id={`${uid}_sh`} cx="50%" cy="50%" r="50%">
            <stop offset="0%" stopColor="#0F172A" stopOpacity="0.28" />
            <stop offset="100%" stopColor="#0F172A" stopOpacity="0" />
          </radialGradient>
        </defs>

        <ellipse cx="56" cy="113" rx="22" ry="4.8" fill={`url(#${uid}_sh)`} />
        <ellipse cx="124" cy="113" rx="22" ry="4.8" fill={`url(#${uid}_sh)`} />

        <path
          d="M44 58 C42 13, 138 13, 136 58"
          stroke="#1E293B"
          strokeWidth="8.6"
          strokeLinecap="round"
        />
        <path
          d="M44 58 C42 13, 138 13, 136 58"
          stroke={`url(#${uid}_band)`}
          strokeWidth="7"
          strokeLinecap="round"
        />
        <path
          d="M52 38 C60 18, 120 18, 128 38"
          stroke="rgba(255,255,255,0.42)"
          strokeWidth="1.6"
          strokeLinecap="round"
        />

        <path
          d="M43 53 L41 68"
          stroke={`url(#${uid}_yoke)`}
          strokeWidth="4.2"
          strokeLinecap="round"
        />
        <path
          d="M137 53 L139 68"
          stroke={`url(#${uid}_yoke)`}
          strokeWidth="4.2"
          strokeLinecap="round"
        />
        <circle cx="43.5" cy="54" r="3.4" fill={`url(#${uid}_yoke)`} />
        <circle cx="136.5" cy="54" r="3.4" fill={`url(#${uid}_yoke)`} />

        <g transform="rotate(-6 62 86)">
          <rect x="52" y="61" width="17" height="46" rx="8.5" fill={`url(#${uid}_pad)`} />
          <path
            d="M57 67 C55 78, 55 92, 57 101"
            stroke="rgba(255,255,255,0.16)"
            strokeWidth="1.4"
            strokeLinecap="round"
          />
        </g>
        <g transform="rotate(6 118 86)">
          <rect x="111" y="61" width="17" height="46" rx="8.5" fill={`url(#${uid}_pad)`} />
          <path
            d="M123 67 C125 78, 125 92, 123 101"
            stroke="rgba(255,255,255,0.16)"
            strokeWidth="1.4"
            strokeLinecap="round"
          />
        </g>

        <g transform="rotate(-6 45 86)">
          <ellipse
            cx="45"
            cy="86"
            rx="14.5"
            ry="23.5"
            fill={`url(#${uid}_cupl)`}
            stroke="rgba(255,255,255,0.3)"
            strokeWidth="0.9"
          />
          <ellipse cx="42" cy="79" rx="3" ry="11" fill="#FFFFFF" opacity="0.24" />
          <circle cx="43" cy="96" r="2.2" fill="#94A3B8" opacity="0.8" />
        </g>
        <g transform="rotate(6 135 86)">
          <ellipse
            cx="135"
            cy="86"
            rx="14.5"
            ry="23.5"
            fill={`url(#${uid}_cupr)`}
            stroke="rgba(255,255,255,0.3)"
            strokeWidth="0.9"
          />
          <ellipse cx="138" cy="79" rx="3" ry="11" fill="#FFFFFF" opacity="0.24" />
          <circle cx="137" cy="96" r="2.2" fill="#94A3B8" opacity="0.8" />
        </g>
      </svg>
    );
  }

  if (category === "generic-buds") {
    return (
      <svg
        className="artwork-svg"
        style={{ height }}
        viewBox="0 0 216 116"
        fill="none"
        aria-label="Bluetooth Wireless Earbuds"
      >
        <defs>
          <radialGradient id={`${uid}_pod`} cx="32%" cy="24%" r="76%">
            <stop offset="0%" stopColor="#F8FAFC" />
            <stop offset="45%" stopColor="#D8E0EB" />
            <stop offset="85%" stopColor="#9BA8BC" />
            <stop offset="100%" stopColor="#768499" />
          </radialGradient>
          <linearGradient id={`${uid}_acc`} x1="0%" y1="0%" x2="0%" y2="100%">
            <stop offset="0%" stopColor="#64748B" />
            <stop offset="50%" stopColor="#CBD5E1" />
            <stop offset="100%" stopColor="#475569" />
          </linearGradient>
          <radialGradient id={`${uid}_tip`} cx="35%" cy="30%" r="70%">
            <stop offset="0%" stopColor="#64748B" />
            <stop offset="100%" stopColor="#334155" />
          </radialGradient>
          <linearGradient id={`${uid}_case`} x1="15%" y1="5%" x2="88%" y2="100%">
            <stop offset="0%" stopColor="#F8FAFC" />
            <stop offset="48%" stopColor="#E2E8F0" />
            <stop offset="88%" stopColor="#BAC5D4" />
            <stop offset="100%" stopColor="#9AA7B8" />
          </linearGradient>
          <linearGradient id={`${uid}_lid`} x1="50%" y1="0%" x2="50%" y2="100%">
            <stop offset="0%" stopColor="#B9C5D6" />
            <stop offset="100%" stopColor="#EEF2F6" />
          </linearGradient>
          <radialGradient id={`${uid}_sh`} cx="50%" cy="50%" r="50%">
            <stop offset="0%" stopColor="#1E293B" stopOpacity="0.22" />
            <stop offset="100%" stopColor="#1E293B" stopOpacity="0" />
          </radialGradient>
        </defs>

        <ellipse cx="44" cy="96" rx="16" ry="4.5" fill={`url(#${uid}_sh)`} />
        <ellipse cx="86" cy="96" rx="16" ry="4.5" fill={`url(#${uid}_sh)`} />
        <ellipse cx="156" cy="96" rx="37" ry="6.2" fill={`url(#${uid}_sh)`} />

        <g transform="translate(18, 22)">
          <path
            d="M12 22 C4 20, 1 28, 3 34 C5 40, 13 40, 17 36 Z"
            fill={`url(#${uid}_tip)`}
          />
          <path
            d="M24 34 L27 64 C27.4 67.5, 34 67.5, 34.4 64 L35.2 31 Z"
            fill={`url(#${uid}_pod)`}
          />
          <rect
            x="29.4"
            y="34"
            width="2.8"
            height="24"
            rx="1.4"
            fill={`url(#${uid}_acc)`}
            opacity="0.72"
          />
          <path
            d="M14 23 C16 12, 32 11, 36.5 21 C39.5 28, 37 38, 29.5 39.5 C21.5 41, 13 34, 14 23 Z"
            fill={`url(#${uid}_pod)`}
            stroke="rgba(255,255,255,0.75)"
            strokeWidth="0.7"
          />
          <path
            d="M19 18 C23 15, 30 15.5, 33 20"
            stroke="#FFFFFF"
            strokeWidth="2"
            strokeLinecap="round"
            opacity="0.85"
          />
          <circle cx="24" cy="24" r="2.6" fill="#334155" opacity="0.72" />
        </g>

        <g transform="translate(110, 22) scale(-1, 1)">
          <path
            d="M12 22 C4 20, 1 28, 3 34 C5 40, 13 40, 17 36 Z"
            fill={`url(#${uid}_tip)`}
          />
          <path
            d="M24 34 L27 64 C27.4 67.5, 34 67.5, 34.4 64 L35.2 31 Z"
            fill={`url(#${uid}_pod)`}
          />
          <rect
            x="29.4"
            y="34"
            width="2.8"
            height="24"
            rx="1.4"
            fill={`url(#${uid}_acc)`}
            opacity="0.72"
          />
          <path
            d="M14 23 C16 12, 32 11, 36.5 21 C39.5 28, 37 38, 29.5 39.5 C21.5 41, 13 34, 14 23 Z"
            fill={`url(#${uid}_pod)`}
            stroke="rgba(255,255,255,0.75)"
            strokeWidth="0.7"
          />
          <path
            d="M19 18 C23 15, 30 15.5, 33 20"
            stroke="#FFFFFF"
            strokeWidth="2"
            strokeLinecap="round"
            opacity="0.85"
          />
          <circle cx="24" cy="24" r="2.6" fill="#334155" opacity="0.72" />
        </g>

        <g transform="translate(117, 19)">
          <path
            d="M9 26 C9 10, 20 5, 39 5 C58 5, 69 10, 69 26 L69 32 L9 32 Z"
            fill={`url(#${uid}_lid)`}
            stroke="rgba(255,255,255,0.85)"
            strokeWidth="0.9"
          />
          <path
            d="M15 28 C15 16, 23 11, 39 11 C55 11, 63 16, 63 28 Z"
            fill="#94A3B8"
            opacity="0.45"
          />
          <rect
            x="4"
            y="29"
            width="70"
            height="46"
            rx="20"
            fill={`url(#${uid}_case)`}
            stroke="rgba(255,255,255,0.88)"
            strokeWidth="1"
          />
          <rect x="30" y="51" width="18" height="3" rx="1.5" fill="#34C759" />
          <rect x="26" y="48.5" width="26" height="8" rx="4" fill="#34C759" opacity="0.18" />
        </g>
      </svg>
    );
  }

  if (category === "air-pods") {
    return (
      <svg
        className="artwork-svg"
        style={{ height }}
        viewBox="0 0 210 112"
        fill="none"
        aria-label="AirPods"
      >
        <defs>
          <radialGradient id={`${uid}_pod`} cx="32%" cy="22%" r="75%">
            <stop offset="0%" stopColor="#FFFFFF" />
            <stop offset="55%" stopColor="#F0F4FA" />
            <stop offset="100%" stopColor="#BCC7D9" />
          </radialGradient>
          <linearGradient id={`${uid}_case`} x1="10%" y1="0%" x2="90%" y2="100%">
            <stop offset="0%" stopColor="#FFFFFF" />
            <stop offset="50%" stopColor="#F1F5FB" />
            <stop offset="100%" stopColor="#C2CDE0" />
          </linearGradient>
          <radialGradient id={`${uid}_sh`} cx="50%" cy="50%" r="50%">
            <stop offset="0%" stopColor="#1E293B" stopOpacity="0.22" />
            <stop offset="100%" stopColor="#1E293B" stopOpacity="0" />
          </radialGradient>
        </defs>

        <ellipse cx="45" cy="96" rx="15" ry="4.5" fill={`url(#${uid}_sh)`} />
        <ellipse cx="84" cy="96" rx="15" ry="4.5" fill={`url(#${uid}_sh)`} />
        <ellipse cx="151" cy="96" rx="31" ry="6" fill={`url(#${uid}_sh)`} />

        <g transform="translate(24, 15)">
          <path
            d="M22 33 L24 72 C24.3 75.5, 31.3 75.5, 31.6 72 L32.2 30 Z"
            fill={`url(#${uid}_pod)`}
          />
          <path
            d="M24.2 71.5 C25.2 73, 30.4 73, 31.4 71.5 L31 73.6 C30 74.8, 25.6 74.8, 24.6 73.6 Z"
            fill="#9BA8BC"
          />
          <path
            d="M10 23 C10 12, 26 9, 32 18 C35 23, 34 34, 26 36 C17 38, 10 32, 10 23 Z"
            fill={`url(#${uid}_pod)`}
          />
          <path
            d="M15 16.5 C20 13.5, 26 14, 29 18"
            stroke="#FFFFFF"
            strokeWidth="2.2"
            strokeLinecap="round"
            opacity="0.9"
          />
          <ellipse cx="15" cy="24" rx="2.6" ry="5" fill="#1E2430" opacity="0.72" />
          <rect x="21.5" y="18" width="5.5" height="2.6" rx="1.3" fill="#252C3B" opacity="0.75" />
        </g>

        <g transform="translate(105, 15) scale(-1, 1)">
          <path
            d="M22 33 L24 72 C24.3 75.5, 31.3 75.5, 31.6 72 L32.2 30 Z"
            fill={`url(#${uid}_pod)`}
          />
          <path
            d="M24.2 71.5 C25.2 73, 30.4 73, 31.4 71.5 L31 73.6 C30 74.8, 25.6 74.8, 24.6 73.6 Z"
            fill="#9BA8BC"
          />
          <path
            d="M10 23 C10 12, 26 9, 32 18 C35 23, 34 34, 26 36 C17 38, 10 32, 10 23 Z"
            fill={`url(#${uid}_pod)`}
          />
          <path
            d="M15 16.5 C20 13.5, 26 14, 29 18"
            stroke="#FFFFFF"
            strokeWidth="2.2"
            strokeLinecap="round"
            opacity="0.9"
          />
          <ellipse cx="15" cy="24" rx="2.6" ry="5" fill="#1E2430" opacity="0.72" />
          <rect x="21.5" y="18" width="5.5" height="2.6" rx="1.3" fill="#252C3B" opacity="0.75" />
        </g>

        <g transform="translate(120, 14)">
          <path
            d="M8 22 C8 8, 16 4, 31 4 C46 4, 54 8, 54 22 L54 27 L8 27 Z"
            fill="#E3EAF4"
            stroke="rgba(255,255,255,0.85)"
            strokeWidth="0.9"
          />
          <path
            d="M13 24 C13 14, 19 10, 31 10 C43 10, 49 14, 49 24 Z"
            fill="#C4CFE0"
            opacity="0.6"
          />
          <rect
            x="4"
            y="25"
            width="54"
            height="54"
            rx="17"
            fill={`url(#${uid}_case)`}
            stroke="rgba(255,255,255,0.9)"
            strokeWidth="1"
          />
          <rect x="22" y="27.5" width="18" height="2.4" rx="1.2" fill="rgba(100,116,139,0.28)" />
          <circle cx="31" cy="51" r="7" fill="#34C759" opacity="0.22" />
          <circle cx="31" cy="51" r="3.2" fill="#30D158" />
        </g>
      </svg>
    );
  }

  // Default: air-pods-pro (Apple Studio Glossy Ceramic 3D)
  return (
    <svg
      className="artwork-svg"
      style={{ height }}
      viewBox="0 0 210 112"
      fill="none"
      aria-label="AirPods Pro"
    >
      <defs>
        <radialGradient id={`${uid}_pod`} cx="34%" cy="24%" r="76%">
          <stop offset="0%" stopColor="#FFFFFF" />
          <stop offset="52%" stopColor="#F1F4F9" />
          <stop offset="86%" stopColor="#CFD7E5" />
          <stop offset="100%" stopColor="#B9C4D6" />
        </radialGradient>
        <linearGradient id={`${uid}_case`} x1="15%" y1="5%" x2="88%" y2="100%">
          <stop offset="0%" stopColor="#FFFFFF" />
          <stop offset="45%" stopColor="#F2F5FA" />
          <stop offset="85%" stopColor="#D7DFEC" />
          <stop offset="100%" stopColor="#BFCAD9" />
        </linearGradient>
        <linearGradient id={`${uid}_lid`} x1="50%" y1="0%" x2="50%" y2="100%">
          <stop offset="0%" stopColor="#DCE3F0" />
          <stop offset="100%" stopColor="#F7F9FC" />
        </linearGradient>
        <radialGradient id={`${uid}_tip`} cx="35%" cy="30%" r="70%">
          <stop offset="0%" stopColor="#FFFFFF" stopOpacity="0.98" />
          <stop offset="75%" stopColor="#E6ECF5" stopOpacity="0.92" />
          <stop offset="100%" stopColor="#C8D2E3" stopOpacity="0.95" />
        </radialGradient>
        <radialGradient id={`${uid}_sh`} cx="50%" cy="50%" r="50%">
          <stop offset="0%" stopColor="#1E293B" stopOpacity="0.22" />
          <stop offset="100%" stopColor="#1E293B" stopOpacity="0" />
        </radialGradient>
      </defs>

      <ellipse cx="44" cy="96" rx="16" ry="4.5" fill={`url(#${uid}_sh)`} />
      <ellipse cx="83" cy="96" rx="16" ry="4.5" fill={`url(#${uid}_sh)`} />
      <ellipse cx="152" cy="96" rx="37" ry="6.5" fill={`url(#${uid}_sh)`} />

      <g transform="translate(20, 18)">
        <path
          d="M13 18 C4 16, 1 24, 3 31 C5 37, 13 38, 17 34 Z"
          fill={`url(#${uid}_tip)`}
          stroke="rgba(160,174,196,0.45)"
          strokeWidth="0.6"
        />
        <ellipse
          cx="6.5"
          cy="26.5"
          rx="2.3"
          ry="4.8"
          transform="rotate(-12 6.5 26.5)"
          fill="#8E9BB0"
          opacity="0.45"
        />
        <path
          d="M23 33 L26.5 68 C26.8 71.5, 34 71.5, 34.4 68 L35 31 Z"
          fill={`url(#${uid}_pod)`}
        />
        <rect x="28.2" y="45" width="3.2" height="12" rx="1.6" fill="rgba(148,163,184,0.28)" />
        <path
          d="M26.8 67.6 C27.8 69.2, 33.2 69.2, 34.2 67.6 L33.8 70 C32.6 71.2, 28.4 71.2, 27.2 70 Z"
          fill="#9AA7BC"
        />
        <path
          d="M14 20 C16 10, 32 9, 36 18 C39 25, 37 35, 30 37 C23 39, 13 33, 14 20 Z"
          fill={`url(#${uid}_pod)`}
        />
        <path
          d="M19 16 C23 13, 30 13.5, 32.5 18"
          stroke="#FFFFFF"
          strokeWidth="2.4"
          strokeLinecap="round"
          opacity="0.9"
        />
        <rect
          x="22"
          y="17.5"
          width="7.2"
          height="3.2"
          rx="1.6"
          transform="rotate(-12 22 17.5)"
          fill="#1E2430"
          opacity="0.82"
        />
        <circle cx="20.5" cy="27" r="2.2" fill="#222938" opacity="0.72" />
      </g>

      <g transform="translate(107, 18) scale(-1, 1)">
        <path
          d="M13 18 C4 16, 1 24, 3 31 C5 37, 13 38, 17 34 Z"
          fill={`url(#${uid}_tip)`}
          stroke="rgba(160,174,196,0.45)"
          strokeWidth="0.6"
        />
        <ellipse
          cx="6.5"
          cy="26.5"
          rx="2.3"
          ry="4.8"
          transform="rotate(-12 6.5 26.5)"
          fill="#8E9BB0"
          opacity="0.45"
        />
        <path
          d="M23 33 L26.5 68 C26.8 71.5, 34 71.5, 34.4 68 L35 31 Z"
          fill={`url(#${uid}_pod)`}
        />
        <rect x="28.2" y="45" width="3.2" height="12" rx="1.6" fill="rgba(148,163,184,0.28)" />
        <path
          d="M26.8 67.6 C27.8 69.2, 33.2 69.2, 34.2 67.6 L33.8 70 C32.6 71.2, 28.4 71.2, 27.2 70 Z"
          fill="#9AA7BC"
        />
        <path
          d="M14 20 C16 10, 32 9, 36 18 C39 25, 37 35, 30 37 C23 39, 13 33, 14 20 Z"
          fill={`url(#${uid}_pod)`}
        />
        <path
          d="M19 16 C23 13, 30 13.5, 32.5 18"
          stroke="#FFFFFF"
          strokeWidth="2.4"
          strokeLinecap="round"
          opacity="0.9"
        />
        <rect
          x="22"
          y="17.5"
          width="7.2"
          height="3.2"
          rx="1.6"
          transform="rotate(-12 22 17.5)"
          fill="#1E2430"
          opacity="0.82"
        />
        <circle cx="20.5" cy="27" r="2.2" fill="#222938" opacity="0.72" />
      </g>

      <g transform="translate(113, 16)">
        <path
          d="M8 22 C8 8, 18 3, 39 3 C60 3, 70 8, 70 22 L70 28 L8 28 Z"
          fill={`url(#${uid}_lid)`}
          stroke="rgba(255,255,255,0.85)"
          strokeWidth="0.9"
        />
        <path
          d="M13 24 C13 13, 21 9, 39 9 C57 9, 65 13, 65 24 Z"
          fill="#C7D1E2"
          opacity="0.58"
        />
        <ellipse cx="26" cy="24.5" rx="9" ry="3.2" fill="#9AA6BC" opacity="0.55" />
        <ellipse cx="52" cy="24.5" rx="9" ry="3.2" fill="#9AA6BC" opacity="0.55" />
        <rect x="24" y="25.5" width="30" height="2.4" rx="1.2" fill="#AEB8C9" />
        <rect
          x="4"
          y="26"
          width="70"
          height="50"
          rx="18"
          fill={`url(#${uid}_case)`}
          stroke="rgba(255,255,255,0.9)"
          strokeWidth="1"
        />
        <path
          d="M14 28.5 L64 28.5"
          stroke="#FFFFFF"
          strokeWidth="2"
          strokeLinecap="round"
          opacity="0.85"
        />
        <rect x="29" y="28.5" width="20" height="2.6" rx="1.3" fill="rgba(100,116,139,0.28)" />
        <circle cx="39" cy="49" r="7.5" fill="#34C759" opacity="0.22" />
        <circle cx="39" cy="49" r="3.4" fill="#30D158" />
        <circle cx="38.2" cy="48.2" r="1.1" fill="#D4FFE0" />
      </g>
    </svg>
  );
}
