import { useId } from "react";
import { motion, type Transition } from "framer-motion";

interface SegmentedPillsProps<T extends string | number> {
  options: ReadonlyArray<{ value: T; label: string; ariaLabel?: string }>;
  value: T;
  onChange: (next: T) => void;
  disabled?: boolean;
  ariaLabel: string;
  indicatorTransition: Transition;
}

export function SegmentedPills<T extends string | number>({
  options,
  value,
  onChange,
  disabled = false,
  ariaLabel,
  indicatorTransition,
}: SegmentedPillsProps<T>) {
  const groupId = useId();
  const gridColsClass =
    options.length === 2
      ? "grid-cols-2"
      : options.length === 4
        ? "grid-cols-4"
        : options.length === 5
          ? "grid-cols-5"
          : "grid-cols-3";

  return (
    <div
      role="radiogroup"
      aria-label={ariaLabel}
      className={`recessed-well grid ${gridColsClass} gap-0.5 rounded-[12px] p-0.5 transition-opacity ${
        disabled ? "pointer-events-none opacity-40" : ""
      }`}
    >
      {options.map((opt) => {
        const selected = value === opt.value;
        return (
          <motion.button
            key={String(opt.value)}
            type="button"
            role="radio"
            whileTap={{ scale: 0.95 }}
            aria-checked={selected}
            aria-label={opt.ariaLabel}
            disabled={disabled}
            onClick={() => onChange(opt.value)}
            className={`ui-transition relative truncate rounded-[10px] px-2 py-1.5 text-[12.5px] font-medium ${
              selected
                ? "text-[#F8FAFC]"
                : "text-[#949BA8] hover:text-[#CBD5E1]"
            }`}
          >
            {selected && (
              <motion.span
                layoutId={`segmented-active-${groupId}`}
                transition={indicatorTransition}
                aria-hidden="true"
                className="surface-selected pointer-events-none absolute inset-0 rounded-[10px]"
              >
                <span className="active-indicator-h absolute inset-x-3 bottom-0" />
              </motion.span>
            )}
            <span className="relative z-10">{opt.label}</span>
          </motion.button>
        );
      })}
    </div>
  );
}
