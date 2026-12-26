import { duotoneOpacity, IconSvg, type ShellIconProps } from "./IconSvg";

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
      <rect
        x="5"
        y="4.5"
        width="14"
        height="16.5"
        rx="2.4"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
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
      <rect
        x="3.5"
        y="4"
        width="17"
        height="16"
        rx="2.4"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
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
      <rect
        x="3"
        y="4.5"
        width="18"
        height="15"
        rx="2.4"
        fill="currentColor"
        fillOpacity={duotoneOpacity(active)}
      />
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
