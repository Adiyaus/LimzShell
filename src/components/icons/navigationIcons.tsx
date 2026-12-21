import { IconSvg, type ShellIconProps } from "./IconSvg";

// --- Navigation & Basic Primitives ---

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
