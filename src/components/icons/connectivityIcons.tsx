import { duotoneOpacity, IconSvg, type ShellIconProps } from "./IconSvg";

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
      <rect
        x="2.5"
        y="6.5"
        width="16.5"
        height="11"
        rx="2.8"
        fill="currentColor"
        fillOpacity={0.14}
      />
      <rect
        x="4.6"
        y="8.6"
        width="9.5"
        height="6.8"
        rx="1.4"
        fill="currentColor"
        fillOpacity={0.78}
        stroke="none"
      />
      <path d="M21 10v4" strokeWidth={2.2} />
    </IconSvg>
  );
}

export function IconBatteryCharging({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} glowColor="rgba(52, 211, 153, 0.5)" {...props}>
      <rect
        x="2.5"
        y="6.5"
        width="16.5"
        height="11"
        rx="2.8"
        fill="currentColor"
        fillOpacity={0.2}
      />
      <path d="m11.8 8.3-2.6 3.8h3.4l-2.4 3.6" strokeWidth={2} />
      <path d="M21 10v4" strokeWidth={2.2} />
    </IconSvg>
  );
}

export function IconBatteryWarning({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} glowColor="rgba(248, 113, 113, 0.5)" {...props}>
      <rect
        x="2.5"
        y="6.5"
        width="16.5"
        height="11"
        rx="2.8"
        fill="currentColor"
        fillOpacity={0.22}
      />
      <path d="M10.75 9.2v3.3" strokeWidth={2.1} />
      <circle cx="10.75" cy="14.9" r="1" fill="currentColor" stroke="none" />
      <path d="M21 10v4" strokeWidth={2.2} />
    </IconSvg>
  );
}

export function IconZap({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} strokeWidth={1.8} {...props}>
      <path d="M13.5 2.5 5.5 13h6l-1 8.5L18.5 11h-6l1-8.5Z" fill="currentColor" fillOpacity={0.9} />
    </IconSvg>
  );
}

export function IconLaptop({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <rect
        x="4"
        y="5"
        width="16"
        height="11"
        rx="2"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
      <path d="M2.2 18.5h19.6" strokeWidth={2.1} />
    </IconSvg>
  );
}

export function IconHeadphones({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <path d="M4 13.5a8 8 0 0 1 16 0" />
      <rect
        x="3"
        y="13"
        width="4"
        height="6.5"
        rx="1.6"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
      <rect
        x="17"
        y="13"
        width="4"
        height="6.5"
        rx="1.6"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
    </IconSvg>
  );
}

export function IconMouse({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <rect
        x="6"
        y="3"
        width="12"
        height="18"
        rx="6"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
      <path d="M12 6.5v3.2" strokeWidth={2.2} />
    </IconSvg>
  );
}

export function IconKeyboard({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <rect
        x="2.5"
        y="5.5"
        width="19"
        height="13"
        rx="2.5"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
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
      <rect
        x="6.5"
        y="2.8"
        width="11"
        height="18.4"
        rx="2.5"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
      <path d="M10.5 18h3" />
    </IconSvg>
  );
}

export function IconSpeaker({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <rect
        x="5"
        y="2.8"
        width="14"
        height="18.4"
        rx="2.6"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
      <circle cx="12" cy="14" r="3.4" fill="currentColor" fillOpacity={0.28} />
      <circle cx="12" cy="7.2" r="1.2" fill="currentColor" stroke="none" />
    </IconSvg>
  );
}
