import { IconLock, IconMoon, IconPower, IconReset, IconTimer } from "@/components/icons/ShellIcons";

export function SearchCommandGlyph({
  commandText,
  confirmArmed,
  active,
}: {
  commandText: string;
  confirmArmed: boolean;
  active: boolean;
}) {
  const head = commandText.split(" ")[0];
  const iconTone =
    head === "shutdown"
      ? "text-[var(--semantic-crimson)]"
      : head === "restart"
        ? "text-[var(--semantic-amber)]"
        : head === "sleep"
          ? "text-[var(--semantic-sky)]"
          : head === "lock" || head === "pomo"
            ? "text-[var(--semantic-emerald)]"
            : active
              ? "text-[var(--shell-text-primary)]"
              : "text-[var(--shell-text-secondary)]";
  const glowColor =
    confirmArmed && head === "restart"
      ? "var(--semantic-amber-border)"
      : confirmArmed
        ? "var(--semantic-crimson-border)"
        : head === "pomo" || head === "lock"
          ? "var(--semantic-emerald-border)"
          : head === "sleep"
            ? "var(--semantic-sky-border)"
            : undefined;

  return (
    <span className="flex h-[22px] w-[22px] shrink-0 items-center justify-center">
      {head === "pomo" ? (
        <IconTimer
          active={active}
          glowColor={glowColor}
          className={`h-[20px] w-[20px] ${iconTone}`}
        />
      ) : head === "lock" ? (
        <IconLock
          active={active}
          glowColor={glowColor}
          className={`h-[20px] w-[20px] ${iconTone}`}
        />
      ) : head === "sleep" ? (
        <IconMoon
          active={active}
          glowColor={glowColor}
          className={`h-[20px] w-[20px] ${iconTone}`}
        />
      ) : head === "restart" ? (
        <IconReset
          active={active || confirmArmed}
          glowColor={glowColor}
          className={`h-[20px] w-[20px] ${iconTone}`}
        />
      ) : (
        <IconPower
          active={active || confirmArmed}
          glowColor={glowColor}
          className={`h-[20px] w-[20px] ${iconTone}`}
        />
      )}
    </span>
  );
}
