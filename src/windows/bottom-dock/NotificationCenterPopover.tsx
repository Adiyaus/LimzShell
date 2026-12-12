import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { AnimatePresence, motion } from "framer-motion";
import { Bell, BellOff, ExternalLink, Moon, Trash2, X } from "lucide-react";
import { GLASS_SPRING_TRANSITION } from "@/components/glass/GlassSurface";
import type { NotificationsState } from "@/types/ipc";
import { ISLAND_MICRO_SPRING } from "./MorphingIslandShell";
import { formatNotificationRelativeTime } from "./dockHelpers";

export function NotificationCenterPanel({
  state,
  onUpdateState,
  onOpenWindowsPanel,
}: {
  state: NotificationsState;
  onUpdateState: (next: NotificationsState) => void;
  onOpenWindowsPanel: () => void;
}) {
  const [nowMs, setNowMs] = useState(() => Date.now());

  useEffect(() => {
    const timer = window.setInterval(() => setNowMs(Date.now()), 30_000);
    return () => window.clearInterval(timer);
  }, []);

  const handleToggleDnd = () => {
    const nextDnd = !state.dndEnabled;
    onUpdateState({ ...state, dndEnabled: nextDnd });
    void invoke<NotificationsState>("set_dnd_enabled", { enabled: nextDnd })
      .then(onUpdateState)
      .catch(() => {});
  };

  const handleDismiss = (id: string) => {
    onUpdateState({
      ...state,
      items: state.items.filter((item) => item.id !== id),
    });
    void invoke<NotificationsState>("dismiss_notification", { id })
      .then(onUpdateState)
      .catch(() => {});
  };

  const handleClearAll = () => {
    onUpdateState({ ...state, items: [], unreadCount: 0 });
    void invoke<NotificationsState>("clear_all_notifications")
      .then(onUpdateState)
      .catch(() => {});
  };

  return (
    <div className="p-3.5 text-xs">
      <div className="mb-2.5 flex items-center justify-between gap-2">
        <div className="flex items-center gap-1.5 font-semibold text-white/95">
          {state.dndEnabled ? (
            <BellOff className="h-3.5 w-3.5 text-indigo-300" />
          ) : (
            <Bell className="h-3.5 w-3.5 text-sky-300" />
          )}
          <span>Notifications</span>
          {state.items.length > 0 && (
            <span className="rounded-full bg-white/[0.08] px-1.5 py-0.2 text-[9.5px] font-medium text-[#8E8E93] tabular-nums">
              {state.items.length}
            </span>
          )}
        </div>

        <div className="flex items-center gap-1.5">
          <motion.button
            type="button"
            onClick={handleToggleDnd}
            whileHover={{ scale: 1.04 }}
            whileTap={{ scale: 0.94 }}
            transition={ISLAND_MICRO_SPRING}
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
            onClick={handleClearAll}
            disabled={state.items.length === 0}
            whileHover={state.items.length > 0 ? { scale: 1.04 } : undefined}
            whileTap={state.items.length > 0 ? { scale: 0.94 } : undefined}
            transition={ISLAND_MICRO_SPRING}
            title="Clear all notifications"
            aria-label="Clear all notifications"
            className="oled-interactive flex cursor-pointer items-center gap-1 rounded-full px-2 py-0.5 text-[10px] text-white/80 hover:text-white disabled:cursor-not-allowed disabled:opacity-35"
          >
            <Trash2 className="h-2.5 w-2.5" />
            <span>Clear All</span>
          </motion.button>
        </div>
      </div>

      {state.items.length === 0 ? (
        <div className="oled-card flex flex-col items-center justify-center rounded-2xl px-3 py-8 text-center">
          {state.dndEnabled ? (
            <Moon className="mb-2 h-6 w-6 text-indigo-300/65" />
          ) : (
            <Bell className="mb-2 h-6 w-6 text-[#8E8E93]/60" />
          )}
          <p className="text-[11.5px] font-medium text-white/85">
            No new notifications
          </p>
          <p className="mt-0.5 text-[10px] text-[#8E8E93]">
            {state.dndEnabled
              ? "Do Not Disturb is silencing alerts"
              : "You're all caught up"}
          </p>
        </div>
      ) : (
        <div className="pill-scroll max-h-[256px] space-y-1.5 overflow-y-auto pr-0.5">
          <AnimatePresence mode="popLayout" initial={false}>
            {state.items.map((item) => (
              <motion.div
                key={item.id}
                layout
                initial={{ opacity: 0, y: 8, scale: 0.96 }}
                animate={{ opacity: 1, y: 0, scale: 1 }}
                exit={{ opacity: 0, x: 24, scale: 0.94 }}
                transition={GLASS_SPRING_TRANSITION}
                style={{ willChange: "transform, opacity" }}
                className="group oled-card rounded-xl p-2.5 transition-colors hover:border-white/18 hover:bg-[#16161c]"
              >
                <div className="mb-1 flex items-center justify-between gap-2">
                  <div className="flex min-w-0 items-center gap-1.5">
                    <span
                      className={`h-1.5 w-1.5 shrink-0 rounded-full ${
                        item.source === "internal" ? "bg-emerald-400" : "bg-sky-400"
                      }`}
                    />
                    <span className="truncate text-[10px] font-semibold uppercase tracking-wide text-[#8E8E93]">
                      {item.appName}
                    </span>
                  </div>

                  <div className="flex shrink-0 items-center gap-1.5">
                    <span className="text-[9.5px] text-[#8E8E93] tabular-nums">
                      {formatNotificationRelativeTime(item.timestampMs, nowMs)}
                    </span>
                    <button
                      type="button"
                      onClick={() => handleDismiss(item.id)}
                      aria-label={`Dismiss ${item.title}`}
                      className="flex h-4 w-4 cursor-pointer items-center justify-center rounded text-[#8E8E93] transition-colors hover:bg-white/10 hover:text-white"
                    >
                      <X className="h-3 w-3" />
                    </button>
                  </div>
                </div>

                {item.title && (
                  <p className="truncate text-[11px] font-semibold text-white/95">
                    {item.title}
                  </p>
                )}
                {item.body && (
                  <p className="mt-0.5 line-clamp-2 text-[10.5px] leading-snug text-[#8E8E93]">
                    {item.body}
                  </p>
                )}
              </motion.div>
            ))}
          </AnimatePresence>
        </div>
      )}

      <div className="mt-2.5 flex items-center justify-between border-t border-white/[0.06] pt-2">
        <span className="text-[10px] text-[#8E8E93]">
          {state.dndEnabled ? "Do Not Disturb active" : "Live Windows & Shell feed"}
        </span>
        <button
          type="button"
          onClick={onOpenWindowsPanel}
          className="flex cursor-pointer items-center gap-1 text-[10px] text-[#8E8E93] transition-colors hover:text-white"
        >
          <span>Windows Panel</span>
          <ExternalLink className="h-2.5 w-2.5" />
        </button>
      </div>
    </div>
  );
}
