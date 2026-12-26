import { IconMoon } from "./connectivityIcons";
import { duotoneOpacity, IconSvg, type ShellIconProps } from "./IconSvg";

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
      <rect
        x="9.2"
        y="9.2"
        width="5.6"
        height="5.6"
        rx="1"
        fill="currentColor"
        fillOpacity={0.36}
      />
      <path d="M9.5 3v3M14.5 3v3M9.5 18v3M14.5 18v3M3 9.5h3M3 14.5h3M18 9.5h3M18 14.5h3" />
    </IconSvg>
  );
}

export function IconMemory({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <rect
        x="2.8"
        y="6.5"
        width="18.4"
        height="9.5"
        rx="2"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
      <rect
        x="6"
        y="9"
        width="3"
        height="4.5"
        rx="0.6"
        fill="currentColor"
        stroke="none"
        fillOpacity={0.6}
      />
      <rect
        x="10.5"
        y="9"
        width="3"
        height="4.5"
        rx="0.6"
        fill="currentColor"
        stroke="none"
        fillOpacity={0.6}
      />
      <rect
        x="15"
        y="9"
        width="3"
        height="4.5"
        rx="0.6"
        fill="currentColor"
        stroke="none"
        fillOpacity={0.6}
      />
      <path d="M6.5 16v2.6M10 16v2.6M14 16v2.6M17.5 16v2.6" />
    </IconSvg>
  );
}
