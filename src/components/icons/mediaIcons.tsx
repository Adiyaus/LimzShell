import { duotoneOpacity, IconSvg, type ShellIconProps } from "./IconSvg";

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

export function IconMic({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <rect
        x="8.75"
        y="3"
        width="6.5"
        height="10.5"
        rx="3.25"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
      <path d="M5.5 11.2a6.5 6.5 0 0 0 13 0" />
      <path d="M12 17.7V21M9 21h6" />
    </IconSvg>
  );
}

export function IconMicOff({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} glowColor="rgba(248, 113, 113, 0.5)" {...props}>
      <path
        d="M8.75 6.25a3.25 3.25 0 0 1 6.5 0v4.1"
        fill="currentColor"
        fillOpacity={0.22}
      />
      <path d="M8.75 10.3v.95a3.25 3.25 0 0 0 5.45 2.4" />
      <path d="M5.5 11.2a6.5 6.5 0 0 0 11.1 4.6" />
      <path d="M12 17.7V21M9 21h6" />
      <path d="m3.5 3.5 17 17" strokeWidth={2.1} />
    </IconSvg>
  );
}
