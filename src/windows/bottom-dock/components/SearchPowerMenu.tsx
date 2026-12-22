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
      "border border-transparent text-[#CBD5E1] hover:border-[#34D399]/25 hover:bg-[#34D399]/14 hover:text-[#34D399] focus-visible:border-[#34D399]/35 focus-visible:bg-[#34D399]/14 focus-visible:text-[#34D399] focus-visible:ring-[#34D399]/55",
    icon: "text-[#34D399]/85 group-hover:text-[#34D399] group-focus-visible:text-[#34D399]",
  },
  sleep: {
    button:
      "border border-transparent text-[#CBD5E1] hover:border-[#60A5FA]/25 hover:bg-[#60A5FA]/14 hover:text-[#60A5FA] focus-visible:border-[#60A5FA]/35 focus-visible:bg-[#60A5FA]/14 focus-visible:text-[#60A5FA] focus-visible:ring-[#60A5FA]/55",
    icon: "text-[#60A5FA]/85 group-hover:text-[#60A5FA] group-focus-visible:text-[#60A5FA]",
  },
  restart: {
    button:
      "border border-transparent text-[#CBD5E1] hover:border-[#FBBF24]/25 hover:bg-[#FBBF24]/14 hover:text-[#FBBF24] focus-visible:border-[#FBBF24]/35 focus-visible:bg-[#FBBF24]/14 focus-visible:text-[#FBBF24] focus-visible:ring-[#FBBF24]/55",
    icon: "text-[#FBBF24]/85 group-hover:text-[#FBBF24] group-focus-visible:text-[#FBBF24]",
  },
  shutdown: {
    button:
      "border border-transparent text-[#CBD5E1] hover:border-[#F87171]/25 hover:bg-[#F87171]/14 hover:text-[#F87171] focus-visible:border-[#F87171]/35 focus-visible:bg-[#F87171]/14 focus-visible:text-[#F87171] focus-visible:ring-[#F87171]/55",
    icon: "text-[#F87171]/85 group-hover:text-[#F87171] group-focus-visible:text-[#F87171]",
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
      className={`ui-transition flex h-9 w-9 shrink-0 items-center justify-center rounded-full ${
        open
          ? "surface-selected text-[#F8FAFC] ring-1 ring-[var(--accent-border)]"
          : "text-[#949BA8] hover:bg-white/[0.06] hover:text-[#F8FAFC]"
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
          className="glass-surface glass-border absolute top-[58px] right-3.5 z-40 w-[168px] rounded-[12px] p-1"
        >
          {POWER_OPTIONS.map((option, idx) => (
            <div key={option.cmd}>
              {option.dividerBefore && (
                <div className="mx-2 my-1 h-px bg-white/[0.065]" aria-hidden="true" />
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
                className={`group ui-transition flex w-full cursor-pointer items-center gap-2.5 rounded-[8px] px-2.5 py-2 text-left text-[13px] font-medium focus-visible:outline-none focus-visible:ring-1 ${POWER_OPTION_TONES[option.cmd].button}`}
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
