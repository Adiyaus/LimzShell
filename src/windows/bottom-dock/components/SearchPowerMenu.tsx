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
  danger?: boolean;
  dividerBefore?: boolean;
}

const POWER_OPTIONS: readonly PowerMenuOption[] = [
  { cmd: "lock", label: "Lock" },
  { cmd: "sleep", label: "Sleep" },
  { cmd: "restart", label: "Restart", dividerBefore: true },
  { cmd: "shutdown", label: "Shutdown", danger: true },
];

interface SearchPowerMenuProps {
  open: boolean;
  onToggle: () => void;
  onClose: (restoreFocus?: boolean) => void;
  onSelect: (cmd: PowerActionCommand) => void;
}

function PowerOptionIcon({ cmd, danger }: { cmd: PowerActionCommand; danger?: boolean }) {
  const cls = danger
    ? "h-4 w-4 shrink-0 text-[#949BA8] transition-colors duration-150 group-hover:text-[#F87171] group-focus-visible:text-[#F87171]"
    : "h-4 w-4 shrink-0 text-[#949BA8] transition-colors duration-150 group-hover:text-[#F8FAFC] group-focus-visible:text-[#F8FAFC]";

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
                className={`group ui-transition flex w-full items-center gap-2.5 rounded-[8px] px-2.5 py-2 text-left text-[13px] font-medium focus-visible:outline-none focus-visible:ring-1 ${
                  option.danger
                    ? "text-[#CBD5E1] hover:bg-[#F87171]/14 hover:text-[#F87171] focus-visible:bg-[#F87171]/14 focus-visible:text-[#F87171] focus-visible:ring-[#F87171]/60"
                    : "text-[#CBD5E1] hover:bg-white/[0.06] hover:text-[#F8FAFC] focus-visible:bg-white/[0.06] focus-visible:text-[#F8FAFC] focus-visible:ring-[var(--accent-ring)]"
                }`}
              >
                <PowerOptionIcon cmd={option.cmd} danger={option.danger} />
                <span>{option.label}</span>
              </motion.button>
            </div>
          ))}
        </motion.div>
      )}
    </AnimatePresence>
  );
}
