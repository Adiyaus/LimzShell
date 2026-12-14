import type { CSSProperties, ReactNode } from "react";

export interface ShellIconProps {
  className?: string;
  size?: number;
  active?: boolean;
  glowColor?: string;
  style?: CSSProperties;
}

const DEFAULT_ACTIVE_GLOW = "rgba(139, 157, 255, 0.48)";

function IconSvg({
  className = "h-4 w-4",
  size,
  active = false,
  glowColor = DEFAULT_ACTIVE_GLOW,
  style,
  strokeWidth = 1.95,
  children,
}: ShellIconProps & { strokeWidth?: number; children: ReactNode }) {
  const mergedStyle: CSSProperties = {
    ...(size !== undefined ? { width: size, height: size } : {}),
    ...(active ? { filter: `drop-shadow(0 0 6px ${glowColor})` } : {}),
    ...style,
  };

  return (
    <svg
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={strokeWidth}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      style={mergedStyle}
      className={className}
    >
      {children}
    </svg>
  );
}

function duotoneOpacity(active?: boolean): number {
  return active ? 0.28 : 0.2;
}

// --- Media & Playback ---

export function IconMediaDisc({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <circle cx="12" cy="12" r="9.5" fill="currentColor" fillOpacity={duotoneOpacity(active)} />
      <circle cx="12" cy="12" r="3.2" fill="currentColor" fillOpacity={0.35} />
      <path d="M8.5 7.4a6 6 0 0 1 7 0" strokeOpacity={0.75} strokeWidth={1.6} />
    </IconSvg>
  );
}

export function IconPlay({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} strokeWidth={1.8} {...props}>
      <path
        d="M7.5 5.4c0-.8.9-1.3 1.6-.9l10 6.6c.6.4.6 1.4 0 1.8l-10 6.6c-.7.4-1.6-.1-1.6-.9V5.4Z"
        fill="currentColor"
        fillOpacity={0.92}
      />
    </IconSvg>
  );
}

export function IconPause({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} strokeWidth={1.8} {...props}>
      <rect x="6.5" y="5" width="4" height="14" rx="1.4" fill="currentColor" fillOpacity={0.92} />
      <rect x="13.5" y="5" width="4" height="14" rx="1.4" fill="currentColor" fillOpacity={0.92} />
    </IconSvg>
  );
}

export function IconSkipBack({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <path d="M5 5.5v13" strokeWidth={2.1} />
      <path
        d="M18.5 6.3v11.4c0 .7-.8 1.1-1.4.7l-8-5.7a.85.85 0 0 1 0-1.4l8-5.7c.6-.4 1.4 0 1.4.7Z"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
    </IconSvg>
  );
}

export function IconSkipForward({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <path d="M19 5.5v13" strokeWidth={2.1} />
      <path
        d="M5.5 6.3v11.4c0 .7.8 1.1 1.4.7l8-5.7a.85.85 0 0 0 0-1.4l-8-5.7c-.6-.4-1.4 0-1.4.7Z"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
    </IconSvg>
  );
}

// --- Pomodoro & Time ---

export function IconTimer({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <path d="M9.5 2.8h5" strokeWidth={2.1} />
      <path d="M12 2.8v2.7" />
      <circle cx="12" cy="13.5" r="8" fill="currentColor" fillOpacity={duotoneOpacity(active)} />
      <path d="M12 13.5l3.2-3.2" strokeWidth={2.05} />
      <circle cx="12" cy="13.5" r="1.1" fill="currentColor" stroke="none" />
    </IconSvg>
  );
}

export function IconCoffee({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <path
        d="M4.5 9.5h11.5v5.8a4.7 4.7 0 0 1-4.7 4.7H9.2a4.7 4.7 0 0 1-4.7-4.7V9.5Z"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
      <path d="M16 10.5h2a2.5 2.5 0 0 1 0 5h-2" />
      <path d="M8 4.2v2.3M12 3.5v3" strokeOpacity={0.85} />
    </IconSvg>
  );
}

export function IconTarget({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <circle cx="12" cy="12" r="9" fill="currentColor" fillOpacity={0.14} />
      <circle cx="12" cy="12" r="5.2" fill="currentColor" fillOpacity={0.22} />
      <circle cx="12" cy="12" r="1.8" fill="currentColor" stroke="none" />
    </IconSvg>
  );
}

export function IconCheckCircle({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <circle cx="12" cy="12" r="9" fill="currentColor" fillOpacity={duotoneOpacity(active)} />
      <path d="m8.6 12.3 2.4 2.4 4.6-4.8" strokeWidth={2.1} />
    </IconSvg>
  );
}

// --- Audio & Display ---

export function IconVolumeMute({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} glowColor="rgba(248, 113, 113, 0.5)" {...props}>
      <path
        d="M11 5.2 6.5 9H3.8A1.3 1.3 0 0 0 2.5 10.3v3.4A1.3 1.3 0 0 0 3.8 15h2.7l4.5 3.8V5.2Z"
        fill="currentColor"
        fillOpacity={0.26}
      />
      <path d="m16 9.5 5 5M21 9.5l-5 5" strokeWidth={2.1} />
    </IconSvg>
  );
}

export function IconVolumeLow({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <path
        d="M11.5 5.2 7 9H4.3A1.3 1.3 0 0 0 3 10.3v3.4A1.3 1.3 0 0 0 4.3 15H7l4.5 3.8V5.2Z"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
      <path d="M15.8 9.6a3.5 3.5 0 0 1 0 4.8" strokeWidth={2.05} />
    </IconSvg>
  );
}

export function IconVolumeMid({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <path
        d="M11 5.2 6.5 9H3.8A1.3 1.3 0 0 0 2.5 10.3v3.4A1.3 1.3 0 0 0 3.8 15h2.7l4.5 3.8V5.2Z"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
      <path d="M15.2 9.4a3.6 3.6 0 0 1 0 5.2" />
      <path d="M18.1 7.2a6.8 6.8 0 0 1 0 9.6" strokeOpacity={0.65} />
    </IconSvg>
  );
}

export function IconVolumeHigh({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <path
        d="M10.5 5.2 6 9H3.5A1.3 1.3 0 0 0 2.2 10.3v3.4A1.3 1.3 0 0 0 3.5 15H6l4.5 3.8V5.2Z"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
      <path d="M14.8 9.2a3.8 3.8 0 0 1 0 5.6" />
      <path d="M17.9 6.6a7.5 7.5 0 0 1 0 10.8" />
    </IconSvg>
  );
}

export function IconSun({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} glowColor="rgba(251, 191, 36, 0.48)" {...props}>
      <circle cx="12" cy="12" r="4.5" fill="currentColor" fillOpacity={0.3} />
      <path d="M12 2.8v2.1M12 19.1v2.1M4.9 4.9l1.5 1.5M17.6 17.6l1.5 1.5M2.8 12h2.1M19.1 12h2.1M4.9 19.1l1.5-1.5M17.6 6.4l1.5-1.5" />
    </IconSvg>
  );
}

// --- Notifications & DND ---

export function IconBell({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <path
        d="M6.2 10.2a5.8 5.8 0 0 1 11.6 0c0 4.2 1.6 5.8 2 6.3H4.2c.4-.5 2-2.1 2-6.3Z"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
      <path d="M9.6 19.2a2.5 2.5 0 0 0 4.8 0" />
      <circle cx="12" cy="3.6" r="0.9" fill="currentColor" stroke="none" />
    </IconSvg>
  );
}

export function IconBellOff({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} glowColor="rgba(251, 191, 36, 0.45)" {...props}>
      <path
        d="M6.4 10.2a5.8 5.8 0 0 1 10.7-3.1c.5.9.7 2 .7 3.1 0 3.7 1.3 5.2 1.8 5.8H4.4c.5-.6 2-2.2 2-5.8Z"
        fill="currentColor"
        fillOpacity={0.18}
      />
      <path d="M9.6 19.2a2.5 2.5 0 0 0 4.8 0" />
      <path d="m3.5 3.5 17 17" strokeWidth={2.1} />
    </IconSvg>
  );
}

export function IconBellRing({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} glowColor="rgba(52, 211, 153, 0.45)" {...props}>
      <path
        d="M6.5 10.4a5.5 5.5 0 0 1 11 0c0 3.8 1.5 5.3 1.9 5.9H4.6c.4-.6 1.9-2.1 1.9-5.9Z"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
      <path d="M9.8 19a2.3 2.3 0 0 0 4.4 0" />
      <path d="M4.2 5.4A8.5 8.5 0 0 1 6.8 3.6M19.8 5.4a8.5 8.5 0 0 0-2.6-1.8" />
    </IconSvg>
  );
}

export function IconMoon({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <path
        d="M19.5 14.5A7.8 7.8 0 0 1 9.5 4.5a7.8 7.8 0 1 0 10 10Z"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
      <circle cx="17.5" cy="6.5" r="1" fill="currentColor" stroke="none" />
    </IconSvg>
  );
}

// --- Connectivity ---

export function IconWifi({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <path
        d="M2.8 8.7a13 13 0 0 1 18.4 0L12 18.8 2.8 8.7Z"
        fill="currentColor"
        fillOpacity={active ? 0.18 : 0.1}
        stroke="none"
      />
      <path d="M3 8.8a13 13 0 0 1 18 0" />
      <path d="M6.4 12.4a8.2 8.2 0 0 1 11.2 0" />
      <path d="M9.7 15.8a3.6 3.6 0 0 1 4.6 0" />
      <circle cx="12" cy="19.2" r="1.35" fill="currentColor" stroke="none" />
    </IconSvg>
  );
}

export function IconWifiOff({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <path d="M3 8.8a13 13 0 0 1 18 0" strokeOpacity={0.55} />
      <path d="M6.8 12.6a7.8 7.8 0 0 1 10.4 0" strokeOpacity={0.55} />
      <circle cx="12" cy="19.2" r="1.25" fill="currentColor" stroke="none" />
      <path d="m3.5 3.5 17 17" strokeWidth={2.1} />
    </IconSvg>
  );
}

export function IconBluetooth({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <path
        d="m12 3.2 5.2 4.6L12 12l5.2 4.2L12 20.8V3.2Z"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
      <path d="m6.8 7.6 10.4 8.6-5.2 4.6V3.2l5.2 4.6L6.8 16.4" />
    </IconSvg>
  );
}

export function IconBluetoothOff({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <path d="m12 3.2 5.2 4.6-2.5 2.1M12 12v8.8l4.5-4M6.8 16.4 12 12" strokeOpacity={0.7} />
      <path d="m3.5 3.5 17 17" strokeWidth={2.1} />
    </IconSvg>
  );
}

// --- Battery & Peripherals ---

export function IconBattery({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <rect x="2.5" y="6.5" width="16.5" height="11" rx="2.8" fill="currentColor" fillOpacity={0.14} />
      <rect x="4.6" y="8.6" width="9.5" height="6.8" rx="1.4" fill="currentColor" fillOpacity={0.78} stroke="none" />
      <path d="M21 10v4" strokeWidth={2.2} />
    </IconSvg>
  );
}

export function IconBatteryCharging({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} glowColor="rgba(52, 211, 153, 0.5)" {...props}>
      <rect x="2.5" y="6.5" width="16.5" height="11" rx="2.8" fill="currentColor" fillOpacity={0.2} />
      <path d="m11.8 8.3-2.6 3.8h3.4l-2.4 3.6" strokeWidth={2} />
      <path d="M21 10v4" strokeWidth={2.2} />
    </IconSvg>
  );
}

export function IconBatteryWarning({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} glowColor="rgba(248, 113, 113, 0.5)" {...props}>
      <rect x="2.5" y="6.5" width="16.5" height="11" rx="2.8" fill="currentColor" fillOpacity={0.22} />
      <path d="M10.75 9.2v3.3" strokeWidth={2.1} />
      <circle cx="10.75" cy="14.9" r="1" fill="currentColor" stroke="none" />
      <path d="M21 10v4" strokeWidth={2.2} />
    </IconSvg>
  );
}

export function IconZap({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} strokeWidth={1.8} {...props}>
      <path
        d="M13.5 2.5 5.5 13h6l-1 8.5L18.5 11h-6l1-8.5Z"
        fill="currentColor"
        fillOpacity={0.9}
      />
    </IconSvg>
  );
}

export function IconLaptop({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <rect x="4" y="5" width="16" height="11" rx="2" fill="currentColor" fillOpacity={duotoneOpacity(active)} />
      <path d="M2.2 18.5h19.6" strokeWidth={2.1} />
    </IconSvg>
  );
}

export function IconHeadphones({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <path d="M4 13.5a8 8 0 0 1 16 0" />
      <rect x="3" y="13" width="4" height="6.5" rx="1.6" fill="currentColor" fillOpacity={duotoneOpacity(active)} />
      <rect x="17" y="13" width="4" height="6.5" rx="1.6" fill="currentColor" fillOpacity={duotoneOpacity(active)} />
    </IconSvg>
  );
}

export function IconMouse({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <rect x="6" y="3" width="12" height="18" rx="6" fill="currentColor" fillOpacity={duotoneOpacity(active)} />
      <path d="M12 6.5v3.2" strokeWidth={2.2} />
    </IconSvg>
  );
}

export function IconKeyboard({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <rect x="2.5" y="5.5" width="19" height="13" rx="2.5" fill="currentColor" fillOpacity={duotoneOpacity(active)} />
      <path d="M6.5 9.5h1M10.5 9.5h1M14.5 9.5h1M17.5 9.5h.5M6.5 13h1M17 13h.5M8.5 15.5h7" />
    </IconSvg>
  );
}

export function IconGamepad({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <path
        d="M6.5 6.5h11a4.5 4.5 0 0 1 4.4 5.3l-.7 3.8a3 3 0 0 1-5.2 1.4l-1.8-2h-4.4l-1.8 2a3 3 0 0 1-5.2-1.4l-.7-3.8a4.5 4.5 0 0 1 4.4-5.3Z"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
      <path d="M7.5 10.8h3M9 9.3v3" />
      <circle cx="15.8" cy="10.2" r="0.9" fill="currentColor" stroke="none" />
      <circle cx="17.6" cy="12" r="0.9" fill="currentColor" stroke="none" />
    </IconSvg>
  );
}

export function IconSmartphone({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <rect x="6.5" y="2.8" width="11" height="18.4" rx="2.5" fill="currentColor" fillOpacity={duotoneOpacity(active)} />
      <path d="M10.5 18h3" />
    </IconSvg>
  );
}

export function IconSpeaker({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <rect x="5" y="2.8" width="14" height="18.4" rx="2.6" fill="currentColor" fillOpacity={duotoneOpacity(active)} />
      <circle cx="12" cy="14" r="3.4" fill="currentColor" fillOpacity={0.28} />
      <circle cx="12" cy="7.2" r="1.2" fill="currentColor" stroke="none" />
    </IconSvg>
  );
}

// --- Weather & Telemetry ---

export function IconWeatherMoon({ active, ...props }: ShellIconProps) {
  return <IconMoon active={active} {...props} />;
}

export function IconWeatherCloud({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <path
        d="M7.2 18.5h9.8a4 4 0 0 0 .5-7.95A5.5 5.5 0 0 0 6.8 9.2a4.3 4.3 0 0 0 .4 9.3Z"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
    </IconSvg>
  );
}

export function IconWeatherRain({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <path
        d="M6.8 14.5h10.2a3.7 3.7 0 0 0 .4-7.35A5.1 5.1 0 0 0 7.2 6.1a3.9 3.9 0 0 0-.4 8.4Z"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
      <path d="m9 17.5-1 2.5M13 17.5l-1 2.5M17 17.5l-1 2.5" strokeWidth={2.05} />
    </IconSvg>
  );
}

export function IconWeatherSnow({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <path
        d="M6.8 14.5h10.2a3.7 3.7 0 0 0 .4-7.35A5.1 5.1 0 0 0 7.2 6.1a3.9 3.9 0 0 0-.4 8.4Z"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
      <circle cx="8.5" cy="18.6" r="1" fill="currentColor" stroke="none" />
      <circle cx="12.5" cy="19.6" r="1" fill="currentColor" stroke="none" />
      <circle cx="16.2" cy="18.3" r="1" fill="currentColor" stroke="none" />
    </IconSvg>
  );
}

export function IconWeatherStorm({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} glowColor="rgba(251, 191, 36, 0.48)" {...props}>
      <path
        d="M6.8 14.2h10.2a3.7 3.7 0 0 0 .4-7.35A5.1 5.1 0 0 0 7.2 5.8a3.9 3.9 0 0 0-.4 8.4Z"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
      <path d="m13 13.8-2.2 3.5h2.7l-1.8 3.5" strokeWidth={2.1} />
    </IconSvg>
  );
}

export function IconCloudOff({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <path
        d="M8.8 17.5h8.2a3.8 3.8 0 0 0 .8-7.5A5.2 5.2 0 0 0 8.5 7.4"
        fill="currentColor"
        fillOpacity={0.14}
      />
      <path d="m3.5 3.5 17 17" strokeWidth={2.1} />
    </IconSvg>
  );
}

export function IconDroplets({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <path
        d="M12 3.5S6.5 9.8 6.5 14a5.5 5.5 0 0 0 11 0c0-4.2-5.5-10.5-5.5-10.5Z"
        fill="currentColor"
        fillOpacity={0.28}
      />
    </IconSvg>
  );
}

export function IconMapPin({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <path
        d="M12 21s6.5-5.6 6.5-11a6.5 6.5 0 1 0-13 0c0 5.4 6.5 11 6.5 11Z"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
      <circle cx="12" cy="10" r="2.2" fill="currentColor" fillOpacity={0.45} />
    </IconSvg>
  );
}

export function IconCpu({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <rect x="6" y="6" width="12" height="12" rx="2.2" fill="currentColor" fillOpacity={0.14} />
      <rect x="9.2" y="9.2" width="5.6" height="5.6" rx="1" fill="currentColor" fillOpacity={0.36} />
      <path d="M9.5 3v3M14.5 3v3M9.5 18v3M14.5 18v3M3 9.5h3M3 14.5h3M18 9.5h3M18 14.5h3" />
    </IconSvg>
  );
}

export function IconMemory({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <rect x="2.8" y="6.5" width="18.4" height="9.5" rx="2" fill="currentColor" fillOpacity={duotoneOpacity(active)} />
      <rect x="6" y="9" width="3" height="4.5" rx="0.6" fill="currentColor" stroke="none" fillOpacity={0.6} />
      <rect x="10.5" y="9" width="3" height="4.5" rx="0.6" fill="currentColor" stroke="none" fillOpacity={0.6} />
      <rect x="15" y="9" width="3" height="4.5" rx="0.6" fill="currentColor" stroke="none" fillOpacity={0.6} />
      <path d="M6.5 16v2.6M10 16v2.6M14 16v2.6M17.5 16v2.6" />
    </IconSvg>
  );
}

// --- Files, Stash & Clipboard ---

export function IconFolder({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <path
        d="M3 7a2 2 0 0 1 2-2h4.2l2 2.2H19a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7Z"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
      <path d="M3.5 10.2h17" strokeOpacity={0.65} />
    </IconSvg>
  );
}

export function IconFolderArchive({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <rect x="3" y="4" width="18" height="4.2" rx="1.2" fill="currentColor" fillOpacity={0.28} />
      <path
        d="M4.5 8.2h15v9.8a2 2 0 0 1-2 2h-11a2 2 0 0 1-2-2V8.2Z"
        fill="currentColor"
        fillOpacity={0.14}
      />
      <path d="M10 12.5h4" strokeWidth={2.1} />
    </IconSvg>
  );
}

export function IconClipboard({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <rect x="5" y="4.5" width="14" height="16.5" rx="2.4" fill="currentColor" fillOpacity={duotoneOpacity(active)} />
      <rect x="9" y="2.8" width="6" height="3" rx="1" fill="currentColor" fillOpacity={0.45} />
      <path d="M8.5 11h7M8.5 14.8h5" />
    </IconSvg>
  );
}

export function IconFile({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <path
        d="M6 3.5h7.8L18.5 8.2v12.3a1.5 1.5 0 0 1-1.5 1.5H6a1.5 1.5 0 0 1-1.5-1.5V5A1.5 1.5 0 0 1 6 3.5Z"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
      <path d="M13.5 3.5v5h5" />
    </IconSvg>
  );
}

export function IconFileText({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <path
        d="M6 3.5h7.8L18.5 8.2v12.3a1.5 1.5 0 0 1-1.5 1.5H6a1.5 1.5 0 0 1-1.5-1.5V5A1.5 1.5 0 0 1 6 3.5Z"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
      <path d="M13.5 3.5v5h5M8.5 12.2h7M8.5 15.8h5" />
    </IconSvg>
  );
}

export function IconFileImage({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <rect x="3.5" y="4" width="17" height="16" rx="2.4" fill="currentColor" fillOpacity={duotoneOpacity(active)} />
      <circle cx="8.8" cy="9.2" r="1.4" fill="currentColor" stroke="none" />
      <path d="m5.5 17 4.2-4.2 3.1 3 2.5-2.3L19 17" />
    </IconSvg>
  );
}

export function IconFileArchive({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <path
        d="M6 3.5h7.8L18.5 8.2v12.3a1.5 1.5 0 0 1-1.5 1.5H6a1.5 1.5 0 0 1-1.5-1.5V5A1.5 1.5 0 0 1 6 3.5Z"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
      <path d="M10.5 7.5v8M9 9.5h3M9 12.8h3" />
    </IconSvg>
  );
}

export function IconFilm({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <rect x="3" y="4.5" width="18" height="15" rx="2.4" fill="currentColor" fillOpacity={duotoneOpacity(active)} />
      <path d="M7.5 4.5v15M16.5 4.5v15M3 9.5h4.5M3 14.5h4.5M16.5 9.5H21M16.5 14.5H21" />
    </IconSvg>
  );
}

export function IconMusicNote({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <path d="M10 17V5.5l8.5-1.7V15" />
      <circle cx="7.5" cy="17.5" r="2.5" fill="currentColor" fillOpacity={0.38} />
      <circle cx="16" cy="15.5" r="2.5" fill="currentColor" fillOpacity={0.38} />
    </IconSvg>
  );
}

export function IconUploadCloud({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <path
        d="M6.8 16.5A4.3 4.3 0 0 1 6.4 8a5.4 5.4 0 0 1 10.5-1.1A4 4 0 0 1 17.5 15"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
      <path d="M12 20v-7.8M9 14.8 12 11.8l3 3" strokeWidth={2.05} />
    </IconSvg>
  );
}

// --- Search, Launcher, Settings & Actions ---

export function IconSearch({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} strokeWidth={2.05} {...props}>
      <circle cx="10.8" cy="10.8" r="6.8" fill="currentColor" fillOpacity={duotoneOpacity(active)} />
      <path d="M8.3 8.3a3.5 3.5 0 0 1 3.6-.8" strokeOpacity={0.65} strokeWidth={1.5} />
      <path d="m16 16 4.5 4.5" strokeWidth={2.2} />
    </IconSvg>
  );
}

export function IconSettings({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <path
        d="M12 4.2 13.7 5l1.8-.3 1 1.6 1.7.7-.1 1.9 1.2 1.4-.9 1.7.4 1.8-1.5 1.1-.6 1.8-1.9-.1-1.4 1.2-1.7-.9-1.8.4-1.1-1.5-1.8-.6.1-1.9-1.2-1.4.9-1.7-.4-1.8 1.5-1.1.6-1.8 1.9.1L12 4.2Z"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
      <circle cx="12" cy="12" r="3" fill="currentColor" fillOpacity={0.32} />
    </IconSvg>
  );
}

export function IconSliders({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <path d="M5 4v16M12 4v16M19 4v16" strokeOpacity={0.6} />
      <circle cx="5" cy="9" r="2.2" fill="currentColor" fillOpacity={0.85} />
      <circle cx="12" cy="15" r="2.2" fill="currentColor" fillOpacity={0.85} />
      <circle cx="19" cy="10" r="2.2" fill="currentColor" fillOpacity={0.85} />
    </IconSvg>
  );
}

export function IconLayers({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <path d="m12 3.5 9 4.5-9 4.5-9-4.5 9-4.5Z" fill="currentColor" fillOpacity={0.3} />
      <path d="m3 12 9 4.5 9-4.5M3 16l9 4.5 9-4.5" />
    </IconSvg>
  );
}

export function IconLayoutGrid({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <rect x="3.5" y="3.5" width="7" height="7" rx="1.8" fill="currentColor" fillOpacity={duotoneOpacity(active)} />
      <rect x="13.5" y="3.5" width="7" height="7" rx="1.8" fill="currentColor" fillOpacity={duotoneOpacity(active)} />
      <rect x="3.5" y="13.5" width="7" height="7" rx="1.8" fill="currentColor" fillOpacity={duotoneOpacity(active)} />
      <rect x="13.5" y="13.5" width="7" height="7" rx="1.8" fill="currentColor" fillOpacity={duotoneOpacity(active)} />
    </IconSvg>
  );
}

export function IconCalculator({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <rect x="4.5" y="3" width="15" height="18" rx="2.5" fill="currentColor" fillOpacity={duotoneOpacity(active)} />
      <rect x="7.5" y="6" width="9" height="3.2" rx="0.8" fill="currentColor" fillOpacity={0.42} stroke="none" />
      <circle cx="8.5" cy="12.8" r="0.9" fill="currentColor" stroke="none" />
      <circle cx="12" cy="12.8" r="0.9" fill="currentColor" stroke="none" />
      <circle cx="15.5" cy="12.8" r="0.9" fill="currentColor" stroke="none" />
      <circle cx="8.5" cy="16.5" r="0.9" fill="currentColor" stroke="none" />
      <circle cx="12" cy="16.5" r="0.9" fill="currentColor" stroke="none" />
      <circle cx="15.5" cy="16.5" r="0.9" fill="currentColor" stroke="none" />
    </IconSvg>
  );
}

export function IconAppWindow({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <rect x="3" y="4" width="18" height="16" rx="2.6" fill="currentColor" fillOpacity={duotoneOpacity(active)} />
      <path d="M3 8.8h18" />
      <circle cx="6.2" cy="6.4" r="0.8" fill="currentColor" stroke="none" />
      <circle cx="8.8" cy="6.4" r="0.8" fill="currentColor" stroke="none" />
    </IconSvg>
  );
}

export function IconLock({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <rect x="4.5" y="10.5" width="15" height="10" rx="2.4" fill="currentColor" fillOpacity={duotoneOpacity(active)} />
      <path d="M8 10.5V7.4a4 4 0 0 1 8 0v3.1" />
      <circle cx="12" cy="15.4" r="1.2" fill="currentColor" stroke="none" />
    </IconSvg>
  );
}

export function IconPower({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <circle cx="12" cy="13" r="7.5" fill="currentColor" fillOpacity={0.12} stroke="none" />
      <path d="M12 3.2v8.2M17.3 6.3a7.8 7.8 0 1 1-10.6 0" strokeWidth={2.05} />
    </IconSvg>
  );
}

export function IconPin({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <path
        d="M12 16v5.2M8.2 4.5h7.6l-1.1 5 2.4 2.7H6.9l2.4-2.7-1.1-5Z"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
    </IconSvg>
  );
}

export function IconPinOff({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <path
        d="M12 16v5.2M9.5 4.5h6.3l-1.1 5 1.8 2M6.9 12.2h5.3"
        fill="currentColor"
        fillOpacity={0.14}
      />
      <path d="m3.5 3.5 17 17" strokeWidth={2.05} />
    </IconSvg>
  );
}

export function IconCopy({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <rect x="8.5" y="8.5" width="11.5" height="11.5" rx="2" fill="currentColor" fillOpacity={duotoneOpacity(active)} />
      <path d="M15.5 8.5V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v7.5a2 2 0 0 0 2 2h2.5" />
    </IconSvg>
  );
}

export function IconTrash({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <path d="M4 6.5h16M9.5 4h5" />
      <path
        d="M6.2 6.5h11.6l-.9 12.2a1.8 1.8 0 0 1-1.8 1.8H8.9a1.8 1.8 0 0 1-1.8-1.8L6.2 6.5Z"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
    </IconSvg>
  );
}

export function IconRefresh({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} strokeWidth={2.05} {...props}>
      <path d="M20 11a8 8 0 0 0-14.5-4.5L4 8M4 4.2V8h3.8" />
      <path d="M4 13a8 8 0 0 0 14.5 4.5L20 16M20 19.8V16h-3.8" strokeOpacity={0.75} />
    </IconSvg>
  );
}

export function IconReset({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} strokeWidth={2.05} {...props}>
      <path d="M4.2 12a7.8 7.8 0 1 0 2.3-5.5L4.2 8.8" />
      <path d="M4.2 4.3v4.5h4.5" />
    </IconSvg>
  );
}

export function IconExternalLink({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <path d="M14.5 4.5h5v5M11.2 12.8l8.3-8.3" strokeWidth={2.05} />
      <path
        d="M17.5 13.5v4.5a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V8.5a2 2 0 0 1 2-2h4.5"
        fill="currentColor"
        fillOpacity={0.14}
      />
    </IconSvg>
  );
}

export function IconLink({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} strokeWidth={2.05} {...props}>
      <path d="M10 13.5a4.5 4.5 0 0 0 6.4.4l2.3-2.3a4.5 4.5 0 0 0-6.4-6.4l-1.3 1.3" />
      <path d="M14 10.5a4.5 4.5 0 0 0-6.4-.4l-2.3 2.3a4.5 4.5 0 0 0 6.4 6.4l1.3-1.3" />
    </IconSvg>
  );
}

export function IconGrip({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <circle cx="9" cy="6.5" r="1.2" fill="currentColor" stroke="none" />
      <circle cx="15" cy="6.5" r="1.2" fill="currentColor" stroke="none" />
      <circle cx="9" cy="12" r="1.2" fill="currentColor" stroke="none" />
      <circle cx="15" cy="12" r="1.2" fill="currentColor" stroke="none" />
      <circle cx="9" cy="17.5" r="1.2" fill="currentColor" stroke="none" />
      <circle cx="15" cy="17.5" r="1.2" fill="currentColor" stroke="none" />
    </IconSvg>
  );
}

export function IconPlusSquare({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <rect x="3.5" y="3.5" width="17" height="17" rx="3" fill="currentColor" fillOpacity={duotoneOpacity(active)} />
      <path d="M12 8.2v7.6M8.2 12h7.6" strokeWidth={2.1} />
    </IconSvg>
  );
}

export function IconXCircle({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <circle cx="12" cy="12" r="9" fill="currentColor" fillOpacity={duotoneOpacity(active)} />
      <path d="m9.2 9.2 5.6 5.6M14.8 9.2l-5.6 5.6" strokeWidth={2.05} />
    </IconSvg>
  );
}

export function IconPencil({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <path
        d="M15.8 4.4a2 2 0 0 1 2.8 2.8L8.4 17.4 4.2 18.6l1.2-4.2L15.8 4.4Z"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
    </IconSvg>
  );
}

export function IconArrowLeft(props: ShellIconProps) {
  return (
    <IconSvg strokeWidth={2.1} {...props}>
      <path d="M19 12H5.5M11 6.5 5.2 12l5.8 5.5" />
    </IconSvg>
  );
}

export function IconArrowRight(props: ShellIconProps) {
  return (
    <IconSvg strokeWidth={2.1} {...props}>
      <path d="M5 12h13.5M13 6.5 18.8 12 13 17.5" />
    </IconSvg>
  );
}

export function IconChevronUp(props: ShellIconProps) {
  return (
    <IconSvg strokeWidth={2.15} {...props}>
      <path d="m6.5 14.5 5.5-5.5 5.5 5.5" />
    </IconSvg>
  );
}

export function IconChevronRight(props: ShellIconProps) {
  return (
    <IconSvg strokeWidth={2.15} {...props}>
      <path d="m9.5 6.5 5.5 5.5-5.5 5.5" />
    </IconSvg>
  );
}

export function IconCheck(props: ShellIconProps) {
  return (
    <IconSvg strokeWidth={2.25} {...props}>
      <path d="m5 12.5 4.5 4.5L19 7.5" />
    </IconSvg>
  );
}

export function IconPlus(props: ShellIconProps) {
  return (
    <IconSvg strokeWidth={2.2} {...props}>
      <path d="M12 5.5v13M5.5 12h13" />
    </IconSvg>
  );
}

export function IconMinus(props: ShellIconProps) {
  return (
    <IconSvg strokeWidth={2.2} {...props}>
      <path d="M5.5 12h13" />
    </IconSvg>
  );
}

export function IconX(props: ShellIconProps) {
  return (
    <IconSvg strokeWidth={2.15} {...props}>
      <path d="m6.5 6.5 11 11M17.5 6.5l-11 11" />
    </IconSvg>
  );
}
