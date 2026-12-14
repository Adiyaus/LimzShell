import { AnimatePresence, motion } from "framer-motion";
import { Bell, BellOff, Moon, Trash2, X } from "lucide-react";
import type { NotificationsState } from "@/types/ipc";
import { formatNotificationRelativeTime } from "../bottom-dock/dockHelpers";

interface NotificationsViewProps {
  state: NotificationsState;
  nowMs: number;
  onToggleDnd: () => void;
  onDismiss: (id: string) => void;
  onClearAll: () => void;
}

const MICRO_SPRING = {
  type: "spring",
  stiffness: 520,
  damping: 26,
  mass: 0.6,
} as const;

export function NotificationsView({
  state,
  nowMs,
  onToggleDnd,
  onDismiss,
  onClearAll,
}: NotificationsViewProps) {
  return (
    <div className="flex flex-col gap-2">
      <div className="flex items-center justify-between gap-2 px-0.5">
        <div className="flex items-center gap-1.5 text-[10.5px] font-medium text-[#8E8E93]">
          {state.dndEnabled ? (
            <BellOff className="h-3 w-3 text-indigo-300" />
          ) : (
            <Bell className="h-3 w-3 text-sky-300" />
          )}
          <span>
            {state.dndEnabled
              ? state.items.length > 0
                ? `DND · ${state.items.length} recent`
                : "Do Not Disturb"
              : state.items.length > 0
                ? `${state.items.length} recent`
                : "Feed"}
          </span>
        </div>

        <div className="flex items-center gap-1.5">
          <motion.button
            type="button"
            onClick={onToggleDnd}
            whileHover={{ scale: 1.04 }}
            whileTap={{ scale: 0.94 }}
            transition={MICRO_SPRING}
            title={state.dndEnabled ? "Disable Do Not Disturb" : "Enable Do Not Disturb"}
            aria-label="Toggle Do Not Disturb"
            className={`flex cursor-pointer items-center gap-1 rounded-full border px-2 py-0.5 text-[10px] font-medium transition-colors ${
              state.dndEnabled
                ? "border-indigo-400/45 bg-indigo-500/25 text-indigo-200"
                : "border-white/12 bg-[#16161b] text-[#8E8E93] hover:text-white"
            }`}
          >
            <Moon className="h-2.5 w-2.5" />
            <span>DND</span>
          </motion.button>

          <motion.button
            type="button"
            onClick={onClearAll}
            disabled={state.items.length === 0}
            whileHover={state.items.length > 0 ? { scale: 1.04 } : undefined}
            whileTap={state.items.length > 0 ? { scale: 0.94 } : undefined}
            transition={MICRO_SPRING}
            title="Clear all notifications"
            aria-label="Clear all notifications"
            className="oled-interactive flex cursor-pointer items-center gap-1 rounded-full px-2 py-0.5 text-[10px] font-medium text-white/80 hover:border-rose-400/35 hover:bg-rose-500/15 hover:text-rose-200 disabled:cursor-not-allowed disabled:opacity-35"
          >
            <Trash2 className="h-2.5 w-2.5" />
            <span>Clear All</span>
          </motion.button>
        </div>
      </div>

      {state.items.length === 0 ? (
        <div className="oled-card flex flex-col items-center justify-center rounded-2xl px-3 py-4 text-center">
          {state.dndEnabled ? (
            <Moon className="mb-1 h-4 w-4 text-indigo-300/70" />
          ) : (
            <Bell className="mb-1 h-4 w-4 text-[#8E8E93]/75" />
          )}
          <p className="text-[11px] font-medium text-white/85">
            No new notifications
          </p>
          <p className="mt-0.5 text-[10px] text-[#8E8E93]">
            {state.dndEnabled
              ? "Do Not Disturb is silencing popups"
              : "You're all caught up"}
          </p>
        </div>
      ) : (
        <div
          data-pill-scrollable="true"
          className="pill-scroll flex max-h-[118px] flex-col gap-1.5 overflow-y-auto pr-0.5"
        >
          <AnimatePresence mode="popLayout" initial={false}>
            {state.items.map((item) => (
              <motion.div
                key={item.id}
                layout
                initial={{ opacity: 0, y: 6, scale: 0.97 }}
                animate={{ opacity: 1, y: 0, scale: 1 }}
                exit={{ opacity: 0, x: 20, scale: 0.95 }}
                transition={{ type: "spring", stiffness: 380, damping: 30 }}
                className="group oled-card rounded-xl px-2.5 py-2 transition-colors hover:border-white/20 hover:bg-[#16161c]"
              >
                <div className="mb-0.5 flex items-center justify-between gap-2">
                  <div className="flex min-w-0 items-center gap-1.5">
                    <span
                      className={`h-1.5 w-1.5 shrink-0 rounded-full ${
                        item.source === "internal" ? "bg-emerald-400" : "bg-sky-400"
                      }`}
                    />
                    <span className="truncate text-[9.5px] font-semibold uppercase tracking-wide text-[#8E8E93]">
                      {item.appName}
                    </span>
                  </div>

                  <div className="flex shrink-0 items-center gap-1.5">
                    <span className="text-[9.5px] text-[#8E8E93] tabular-nums">
                      {formatNotificationRelativeTime(item.timestampMs, nowMs)}
                    </span>
                    <button
                      type="button"
                      onClick={() => onDismiss(item.id)}
                      aria-label={`Dismiss ${item.title || item.appName}`}
                      className="flex h-4 w-4 cursor-pointer items-center justify-center rounded text-[#8E8E93] transition-colors hover:bg-white/10 hover:text-white"
                    >
                      <X className="h-2.5 w-2.5" />
                    </button>
                  </div>
                </div>

                {item.title && (
                  <p className="truncate text-[11px] font-semibold text-white/95">
                    {item.title}
                  </p>
                )}
                {item.body && (
                  <p className="mt-0.5 line-clamp-2 text-[10px] leading-snug text-[#8E8E93]">
                    {item.body}
                  </p>
                )}
              </motion.div>
            ))}
          </AnimatePresence>
        </div>
      )}
    </div>
  );
}
