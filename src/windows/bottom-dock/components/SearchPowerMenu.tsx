import { useEffect, useRef, type KeyboardEvent as ReactKeyboardEvent } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  IconLock,
  IconMoon,
  IconPower,
  IconReset,
} from "@/components/icons/ShellIcons";
import type { PowerActionCommand } from "@/types/ipc";

interface PowerMenuOption {
  cmd: PowerActionCommand;
  label: string;
  dividerBefore?: boolean;
}

const POWER_OPTIONS: readonly PowerMenuOption[] = [
  { cmd: "lock", label: "Lock" },
  { cmd: "sleep", label: "Sleep" },
  { cmd: "restart", label: "Restart", dividerBefore: true },
  { cmd: "shutdown", label: "Shutdown" },
];

const POWER_OPTION_TONES: Record<
  PowerActionCommand,
  { button: string; icon: string }
> = {
  lock: {
    button:
      "border border-transparent text-[var(--shell-text-body)] hover:border-[var(--semantic-emerald-border)] hover:bg-[var(--semantic-emerald-soft)] hover:text-[var(--semantic-emerald)] focus-visible:border-[var(--semantic-emerald-border)] focus-visible:bg-[var(--semantic-emerald-soft)] focus-visible:text-[var(--semantic-emerald)] focus-visible:ring-[var(--semantic-emerald-border)]",
    icon: "text-[var(--semantic-emerald)] opacity-85 group-hover:opacity-100 group-focus-visible:opacity-100",
  },
  sleep: {
    button:
      "border border-transparent text-[var(--shell-text-body)] hover:border-[var(--semantic-sky-border)] hover:bg-[var(--semantic-sky-soft)] hover:text-[var(--semantic-sky)] focus-visible:border-[var(--semantic-sky-border)] focus-visible:bg-[var(--semantic-sky-soft)] focus-visible:text-[var(--semantic-sky)] focus-visible:ring-[var(--semantic-sky-border)]",
    icon: "text-[var(--semantic-sky)] opacity-85 group-hover:opacity-100 group-focus-visible:opacity-100",
  },
  restart: {
    button:
      "border border-transparent text-[var(--shell-text-body)] hover:border-[var(--semantic-amber-border)] hover:bg-[var(--semantic-amber-soft)] hover:text-[var(--semantic-amber)] focus-visible:border-[var(--semantic-amber-border)] focus-visible:bg-[var(--semantic-amber-soft)] focus-visible:text-[var(--semantic-amber)] focus-visible:ring-[var(--semantic-amber-border)]",
    icon: "text-[var(--semantic-amber)] opacity-85 group-hover:opacity-100 group-focus-visible:opacity-100",
  },
  shutdown: {
    button:
      "border border-transparent text-[var(--shell-text-body)] hover:border-[var(--semantic-crimson-border)] hover:bg-[var(--semantic-crimson-soft)] hover:text-[var(--semantic-crimson)] focus-visible:border-[var(--semantic-crimson-border)] focus-visible:bg-[var(--semantic-crimson-soft)] focus-visible:text-[var(--semantic-crimson)] focus-visible:ring-[var(--semantic-crimson-border)]",
    icon: "text-[var(--semantic-crimson)] opacity-85 group-hover:opacity-100 group-focus-visible:opacity-100",
  },
};

interface SearchPowerMenuProps {
  open: boolean;
  onToggle: () => void;
  onClose: (restoreFocus?: boolean) => void;
  onSelect: (cmd: PowerActionCommand) => void;
}

function PowerOptionIcon({ cmd }: { cmd: PowerActionCommand }) {
  const cls = `h-4 w-4 shrink-0 transition-colors duration-150 ${POWER_OPTION_TONES[cmd].icon}`;

  if (cmd === "lock") return <IconLock className={cls} />;
  if (cmd === "sleep") return <IconMoon className={cls} />;
  if (cmd === "restart") return <IconReset className={cls} />;
  return <IconPower className={cls} />;
}

export function SearchPowerButton({
  open,
  onToggle,
}: Pick<SearchPowerMenuProps, "open" | "onToggle">) {
  return (
    <motion.button
      type="button"
      whileTap={{ scale: 0.95 }}
      onClick={(e) => {
        e.stopPropagation();
        onToggle();
      }}
      title="Power options"
      aria-label="Power options"
      aria-expanded={open}
      aria-haspopup="menu"
      className={`ui-transition flex h-9 w-9 shrink-0 items-center justify-center rounded-[var(--shell-radius-pill)] ${
        open
          ? "surface-selected text-[var(--shell-text-primary)] ring-1 ring-[var(--accent-border)]"
          : "text-[var(--shell-text-secondary)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)]"
      }`}
    >
      <IconPower active={open} className="h-4 w-4" />
    </motion.button>
  );
}

export function SearchPowerDropdown({
  open,
  onClose,
  onSelect,
}: Omit<SearchPowerMenuProps, "onToggle">) {
  const itemRefs = useRef<Array<HTMLButtonElement | null>>([]);

  useEffect(() => {
    if (!open) return;
    const raf = window.requestAnimationFrame(() => {
      itemRefs.current[0]?.focus({ preventScroll: true });
    });
    return () => window.cancelAnimationFrame(raf);
  }, [open]);

  const handleMenuKeyDown = (e: ReactKeyboardEvent<HTMLDivElement>) => {
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      onClose(true);
      return;
    }

    const currentIdx = itemRefs.current.findIndex((el) => el === document.activeElement);
    if (e.key === "ArrowDown") {
      e.preventDefault();
      e.stopPropagation();
      const next = (currentIdx + 1) % POWER_OPTIONS.length;
      itemRefs.current[next]?.focus({ preventScroll: true });
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      e.stopPropagation();
      const prev =
        currentIdx <= 0 ? POWER_OPTIONS.length - 1 : currentIdx - 1;
      itemRefs.current[prev]?.focus({ preventScroll: true });
    } else if (e.key === "Home") {
      e.preventDefault();
      e.stopPropagation();
      itemRefs.current[0]?.focus({ preventScroll: true });
    } else if (e.key === "End") {
      e.preventDefault();
      e.stopPropagation();
      itemRefs.current[POWER_OPTIONS.length - 1]?.focus({ preventScroll: true });
    }
  };

  return (
    <AnimatePresence>
      {open && (
        <motion.div
          key="search-power-dropdown"
          role="menu"
          aria-label="Power menu"
          initial={{ opacity: 0, scale: 0.95, y: -4 }}
          animate={{ opacity: 1, scale: 1, y: 0 }}
          exit={{ opacity: 0, scale: 0.96, y: -3 }}
          transition={{ duration: 0.14, ease: [0.22, 1, 0.36, 1] }}
          style={{ transformOrigin: "top right" }}
          onClick={(e) => e.stopPropagation()}
          onKeyDown={handleMenuKeyDown}
          className="glass-surface glass-border absolute top-[58px] right-3.5 z-40 w-[168px] rounded-[var(--shell-radius-control)] p-1"
        >
          {POWER_OPTIONS.map((option, idx) => (
            <div key={option.cmd}>
              {option.dividerBefore && (
                <div className="mx-2 my-1 h-px bg-[var(--shell-divider)]" aria-hidden="true" />
              )}
              <motion.button
                ref={(el) => {
                  itemRefs.current[idx] = el;
                }}
                type="button"
                role="menuitem"
                whileTap={{ scale: 0.96 }}
                onClick={(e) => {
                  e.stopPropagation();
                  onSelect(option.cmd);
                }}
                className={`group ui-transition flex w-full cursor-pointer items-center gap-2.5 rounded-[var(--shell-radius-inner)] px-2.5 py-2 text-left text-[13px] font-medium focus-visible:outline-none focus-visible:ring-1 ${POWER_OPTION_TONES[option.cmd].button}`}
              >
                <PowerOptionIcon cmd={option.cmd} />
                <span>{option.label}</span>
              </motion.button>
            </div>
          ))}
        </motion.div>
      )}
    </AnimatePresence>
  );
}
