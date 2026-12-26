import { duotoneOpacity, IconSvg, type ShellIconProps } from "./IconSvg";

// --- Search, Launcher, Settings & Actions ---

export function IconSearch({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} strokeWidth={2.05} {...props}>
      <circle
        cx="10.8"
        cy="10.8"
        r="6.8"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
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
      <rect
        x="3.5"
        y="3.5"
        width="7"
        height="7"
        rx="1.8"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
      <rect
        x="13.5"
        y="3.5"
        width="7"
        height="7"
        rx="1.8"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
      <rect
        x="3.5"
        y="13.5"
        width="7"
        height="7"
        rx="1.8"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
      <rect
        x="13.5"
        y="13.5"
        width="7"
        height="7"
        rx="1.8"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
    </IconSvg>
  );
}

export function IconCalculator({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <rect
        x="4.5"
        y="3"
        width="15"
        height="18"
        rx="2.5"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
      <rect
        x="7.5"
        y="6"
        width="9"
        height="3.2"
        rx="0.8"
        fill="currentColor"
        fillOpacity={0.42}
        stroke="none"
      />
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
      <rect
        x="3"
        y="4"
        width="18"
        height="16"
        rx="2.6"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
      <path d="M3 8.8h18" />
      <circle cx="6.2" cy="6.4" r="0.8" fill="currentColor" stroke="none" />
      <circle cx="8.8" cy="6.4" r="0.8" fill="currentColor" stroke="none" />
    </IconSvg>
  );
}

export function IconLock({ active, ...props }: ShellIconProps) {
  return (
    <IconSvg active={active} {...props}>
      <rect
        x="4.5"
        y="10.5"
        width="15"
        height="10"
        rx="2.4"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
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
      <rect
        x="8.5"
        y="8.5"
        width="11.5"
        height="11.5"
        rx="2"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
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
      <rect
        x="3.5"
        y="3.5"
        width="17"
        height="17"
        rx="3"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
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
